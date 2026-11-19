use crate::view::{self, ViewInput};
use proc_macro2::{Group, Span, TokenStream, TokenTree};
use quote::{ToTokens, quote, quote_spanned};
use std::{env, fs, path::PathBuf};
use syn::{
    Attribute, ExprStruct, FnArg, Generics, Ident, Item, LitStr, Path, Result, Stmt, Token,
    Visibility, braced, parenthesized,
    parse::{Parse, ParseStream, Parser, discouraged::Speculative},
    punctuated::Punctuated,
};

mod keyword {
    syn::custom_keyword!(view);
    syn::custom_keyword!(style);
}

/// Grammar selected by the importing file macro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Named Rust, view and style items.
    Module,
    /// A single root view embedded at its use site.
    Fragment,
}

struct FileInput {
    name: LitStr,
    facade: Option<Path>,
}

impl Parse for FileInput {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let facade = if input.peek(LitStr) {
            None
        } else {
            let path = Path::parse_mod_style(input)?;
            input.parse::<Token![;]>()?;
            Some(path)
        };
        Ok(Self {
            name: input.parse()?,
            facade,
        })
    }
}

/// Expands a file literal at a procedural macro invocation.
pub fn include(input: proc_macro::TokenStream, kind: Source) -> proc_macro::TokenStream {
    syn::parse::<FileInput>(input)
        .and_then(|input| expand_file(&input.name, kind, input.facade.as_ref()))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn expand_file(name: &LitStr, kind: Source, facade: Option<&Path>) -> Result<TokenStream> {
    let relative = name.value();
    let dir = env::var_os("CARGO_MANIFEST_DIR")
        .ok_or_else(|| syn::Error::new(name.span(), "expected a Cargo package directory"))?;
    let path = PathBuf::from(dir).join(&relative);
    if path.extension().is_none_or(|ext| ext != "oxi") {
        return Err(syn::Error::new(name.span(), "expected an .oxi source file"));
    }
    let source = fs::read_to_string(&path)
        .map_err(|error| syn::Error::new(name.span(), format!("{relative}: {error}")))?;
    let generated = match (kind, facade) {
        (Source::Module, None) => module.parse_str(&source),
        (Source::Fragment, None) => syn::parse_str::<ViewInput>(&source).and_then(view::expand),
        (kind, Some(facade)) => {
            // Keep $crate hygiene from the facade's macro_rules wrapper when the
            // dependency is renamed or the consumer only depends on the facade.
            let core: Path = syn::parse2(quote!(#facade::core))?;
            let tokens: TokenStream = source.parse().map_err(|error: proc_macro2::LexError| {
                syn::Error::new(name.span(), format!("{relative}: {error}"))
            })?;
            let tokens = in_file_scope(tokens, name.span());
            match kind {
                Source::Module => {
                    let style: Path = syn::parse2(quote!(#facade::style))?;
                    (|input: ParseStream<'_>| module_with_paths(input, &mut |_| {}, &core, &style))
                        .parse2(tokens)
                }
                Source::Fragment => {
                    (|input: ParseStream<'_>| ViewInput::with_default_core(input, Some(&core)))
                        .parse2(tokens)
                        .and_then(view::expand)
                }
            }
        }
    }
    .map_err(|error| syn::Error::new(name.span(), format!("{relative}: {error}")))?;
    let path = path
        .to_str()
        .ok_or_else(|| syn::Error::new(name.span(), "the Cargo source path must be valid UTF-8"))?;
    // This anonymous const registers the source in rustc's dep-info. Its value
    // is unit, so the application has no template payload or runtime load.
    let dependency = quote!(
        const _: () = {
            let _ = ::core::include_bytes!(#path);
        };
    );
    Ok(match kind {
        Source::Module => quote!(#dependency #generated),
        Source::Fragment => quote!({ #dependency #generated }),
    })
}

// A forwarded path literal keeps the embedding function's syntax context.
// Resolve identifiers from the external file there, while the facade path
// supplied by macro_rules retains its own $crate hygiene.
fn in_file_scope(tokens: TokenStream, caller: Span) -> TokenStream {
    tokens
        .into_iter()
        .map(|token| {
            let span = token.span().resolved_at(caller);
            let mut token = match token {
                TokenTree::Group(group) => {
                    Group::new(group.delimiter(), in_file_scope(group.stream(), caller)).into()
                }
                other => other,
            };
            token.set_span(span);
            token
        })
        .collect()
}

pub(crate) fn module(input: ParseStream<'_>) -> Result<TokenStream> {
    module_with_views(input, &mut |_| {})
}

pub(crate) fn module_with_views(
    input: ParseStream<'_>,
    observe: &mut impl FnMut(&ViewInput),
) -> Result<TokenStream> {
    let core = syn::parse2(quote!(::oxiview_core))?;
    let style = syn::parse2(quote!(::oxiview_style))?;
    module_with_paths(input, observe, &core, &style)
}

fn module_with_paths(
    input: ParseStream<'_>,
    observe: &mut impl FnMut(&ViewInput),
    core: &Path,
    style: &Path,
) -> Result<TokenStream> {
    let mut items = TokenStream::new();
    while !input.is_empty() {
        let ahead = input.fork();
        let attrs = ahead.call(Attribute::parse_outer)?;
        let visibility: Visibility = ahead.parse()?;
        let is_view = ahead.peek(keyword::view);
        if !(is_view || ahead.peek(keyword::style)) || !ahead.peek2(Ident) {
            input.parse::<Item>()?.to_tokens(&mut items);
            continue;
        }
        input.advance_to(&ahead);
        let keyword: Ident = input.parse()?;
        let function = quote_spanned!(keyword.span()=> fn);
        let name: Ident = input.parse()?;
        let generics: Generics = input.parse()?;
        let args;
        parenthesized!(args in input);
        let args = Punctuated::<FnArg, Token![,]>::parse_terminated(&args)?;
        let where_clause: Option<syn::WhereClause> = input.parse()?;
        let body;
        let braces = braced!(body in input);
        let (ty, expression) = if is_view {
            (quote!(#core::View), view_body(&body, observe, core)?)
        } else {
            (quote!(#style::Style), style_body(&body, style)?)
        };
        let mut block = TokenStream::new();
        braces.surround(&mut block, |tokens| tokens.extend(expression));
        items.extend(quote! {
            #(#attrs)* #visibility #function #name #generics(#args) -> #ty #where_clause #block
        });
    }
    Ok(items)
}

fn view_body(
    body: ParseStream<'_>,
    observe: &mut impl FnMut(&ViewInput),
    core: &Path,
) -> Result<TokenStream> {
    let mut setup = TokenStream::new();
    while !body.is_empty() {
        // A block statement or a qualified Rust call can start like a view root.
        let ahead = body.fork();
        let statement = ahead.parse::<Stmt>();
        if (body.peek(Token![<]) || body.peek(syn::token::Brace))
            && (statement.is_err() || ahead.is_empty())
        {
            let input = ViewInput::with_default_core(body, Some(core))?;
            observe(&input);
            let root = view::expand(input)?;
            return Ok(quote!(#setup #root));
        }
        statement?.to_tokens(&mut setup);
        body.advance_to(&ahead);
    }
    Err(body.error("expected a root view after the setup statements"))
}

fn style_body(body: ParseStream<'_>, module: &Path) -> Result<TokenStream> {
    let fields: TokenStream = body.parse()?;
    let mut style: ExprStruct = syn::parse2(quote!(#module::Style { #fields }))?;
    if style.rest.is_none() {
        if style.dot2_token.is_some() {
            return Err(body.error("expected a base style after `..`"));
        }
        if !style.fields.is_empty() && !style.fields.trailing_punct() {
            style.fields.push_punct(Default::default());
        }
        style.dot2_token = Some(Default::default());
        style.rest = Some(syn::parse2(quote!(::core::default::Default::default()))?);
    }
    Ok(style.into_token_stream())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_fragment_and_named_views_emit_the_handwritten_builder_calls() -> Result<()> {
        let source = "<Node style={value}><Node/></Node>";
        let builder = quote!(
            ::oxiview_core::node()
                .style(value)
                .child(::oxiview_core::node())
        );
        let root = view::expand(syn::parse_str::<ViewInput>(source)?)?;
        assert_eq!(root.to_string(), builder.to_string());
        let named = module.parse_str(&format!("pub view sample(value: u32) {{ {source} }}"))?;
        let expected = quote!(pub fn sample(value: u32) -> ::oxiview_core::View { #builder });
        assert_eq!(named.to_string(), expected.to_string());
        Ok(())
    }

    #[test]
    fn setup_blocks_and_qualified_calls_precede_the_root() -> Result<()> {
        let view = module.parse_str(
            "view panel(mut n: u32) {
            { n += 1; }
            <u32 as Default>::default();
            <Node style={n}/>
        }",
        )?;
        let expected = quote! {
            fn panel(mut n: u32) -> ::oxiview_core::View {
                { n += 1; }
                <u32 as Default>::default();
                ::oxiview_core::node().style(n)
            }
        };
        assert_eq!(view.to_string(), expected.to_string());
        Ok(())
    }
}
