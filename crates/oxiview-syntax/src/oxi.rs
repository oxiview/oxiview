use crate::view::{self, ViewInput};
use proc_macro2::TokenStream;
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

/// Expands a package-relative `.oxi` file at a procedural macro invocation.
///
/// Accepts `"relative/file.oxi"` or `crate = path; "relative/file.oxi"`.
/// The plain form uses `::oxiview_core` and `::oxiview_style`. The facade form
/// uses `path` for views and `path::style` for styles. An explicit
/// `crate = ...;` inside the file overrides that default for the views it covers.
pub fn include(input: proc_macro::TokenStream, kind: Source) -> proc_macro::TokenStream {
    syn::parse(input)
        .and_then(|request: IncludeInput| expand_file(&request, kind))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

struct IncludeInput {
    name: LitStr,
    core: Path,
    style: Path,
}

impl Parse for IncludeInput {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let (core, style) = if input.peek(Token![crate]) {
            let path = parse_crate_directive(input)?;
            let style = style_of(&path)?;
            (path, style)
        } else {
            (default_core()?, default_style()?)
        };
        let name: LitStr = input.parse()?;
        if !input.is_empty() {
            return Err(input.error("unexpected tokens after the .oxi file path"));
        }
        Ok(Self { name, core, style })
    }
}

pub(crate) fn parse_include_literal(mac: &syn::Macro) -> Result<LitStr> {
    mac.parse_body::<IncludeInput>().map(|input| input.name)
}

fn expand_file(request: &IncludeInput, kind: Source) -> Result<TokenStream> {
    let name = &request.name;
    let relative = name.value();
    let dir = env::var_os("CARGO_MANIFEST_DIR")
        .ok_or_else(|| syn::Error::new(name.span(), "expected a Cargo package directory"))?;
    let path = PathBuf::from(dir).join(&relative);
    if path.extension().is_none_or(|ext| ext != "oxi") {
        return Err(syn::Error::new(name.span(), "expected an .oxi source file"));
    }
    let source = fs::read_to_string(&path)
        .map_err(|error| syn::Error::new(name.span(), format!("{relative}: {error}")))?;
    let generated = match kind {
        Source::Module if uses_builtin_paths(&request.core, &request.style)? => {
            module.parse_str(&source)
        }
        Source::Module => {
            let core = &request.core;
            let style = &request.style;
            (|input: ParseStream<'_>| module_with_paths(input, core, style, &mut |_| {}))
                .parse_str(&source)
        }
        Source::Fragment => {
            let core = &request.core;
            (|input: ParseStream<'_>| ViewInput::parse_with_default_core(input, core))
                .parse_str(&source)
                .and_then(view::expand)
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

pub(crate) fn module(input: ParseStream<'_>) -> Result<TokenStream> {
    module_with_views(input, &mut |_| {})
}

pub(crate) fn module_with_views(
    input: ParseStream<'_>,
    observe: &mut impl FnMut(&ViewInput),
) -> Result<TokenStream> {
    module_with_paths(input, &default_core()?, &default_style()?, observe)
}

pub(crate) fn module_with_paths(
    input: ParseStream<'_>,
    core: &Path,
    style: &Path,
    observe: &mut impl FnMut(&ViewInput),
) -> Result<TokenStream> {
    // A `crate = path;` written in the file wins over the caller's default.
    let (core, style) = if input.peek(Token![crate]) && input.peek2(Token![=]) {
        let path = parse_crate_directive(input)?;
        let style = style_of(&path)?;
        (path, style)
    } else {
        (core.clone(), style.clone())
    };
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
            let (view_core, expression) = view_body(&body, &core, observe)?;
            (quote!(#view_core::View), expression)
        } else {
            (quote!(#style::Style), style_body(&body, &style)?)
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
    default_core: &Path,
    observe: &mut impl FnMut(&ViewInput),
) -> Result<(Path, TokenStream)> {
    let mut setup = TokenStream::new();
    while !body.is_empty() {
        // A block statement or a qualified Rust call can start like a view root.
        let ahead = body.fork();
        let statement = ahead.parse::<Stmt>();
        let starts_view = body.peek(Token![<])
            || body.peek(syn::token::Brace)
            || (body.peek(Token![crate]) && body.peek2(Token![=]));
        if starts_view && (statement.is_err() || ahead.is_empty()) {
            let input = ViewInput::parse_with_default_core(body, default_core)?;
            let core = input.core.clone();
            observe(&input);
            let root = view::expand(input)?;
            return Ok((core, quote!(#setup #root)));
        }
        statement?.to_tokens(&mut setup);
        body.advance_to(&ahead);
    }
    Err(body.error("expected a root view after the setup statements"))
}

fn style_body(body: ParseStream<'_>, style: &Path) -> Result<TokenStream> {
    let fields: TokenStream = body.parse()?;
    let mut literal: ExprStruct = syn::parse2(quote!(#style::Style { #fields }))?;
    if literal.rest.is_none() {
        if literal.dot2_token.is_some() {
            return Err(body.error("expected a base style after `..`"));
        }
        if !literal.fields.is_empty() && !literal.fields.trailing_punct() {
            literal.fields.push_punct(Default::default());
        }
        literal.dot2_token = Some(Default::default());
        literal.rest = Some(syn::parse2(quote!(::core::default::Default::default()))?);
    }
    Ok(literal.into_token_stream())
}

fn uses_builtin_paths(core: &Path, style: &Path) -> Result<bool> {
    Ok(same_path(core, &default_core()?) && same_path(style, &default_style()?))
}

fn same_path(left: &Path, right: &Path) -> bool {
    left.to_token_stream().to_string() == right.to_token_stream().to_string()
}

fn default_core() -> Result<Path> {
    syn::parse2(quote!(::oxiview_core))
}

fn default_style() -> Result<Path> {
    syn::parse2(quote!(::oxiview_style))
}

fn style_of(core: &Path) -> Result<Path> {
    syn::parse2(quote!(#core::style))
}

fn parse_crate_directive(input: ParseStream<'_>) -> Result<Path> {
    let crate_token = input.parse::<Token![crate]>()?;
    if !input.peek(Token![=]) {
        return Err(syn::Error::new(
            crate_token.span,
            "expected `crate = path;` before the .oxi file",
        ));
    }
    input.parse::<Token![=]>()?;
    let path = Path::parse_mod_style(input)?;
    input.parse::<Token![;]>()?;
    Ok(path)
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
    fn typed_styles_forward_baseline_alignment() -> Result<()> {
        let style = module.parse_str(
            "pub style label() {
                layout: LayoutStyle {
                    align_items: Alignment::Baseline,
                    align_self: Some(Alignment::Baseline),
                    ..Default::default()
                }
            }",
        )?;
        let expected = quote! {
            pub fn label() -> ::oxiview_style::Style {
                ::oxiview_style::Style {
                    layout: LayoutStyle {
                        align_items: Alignment::Baseline,
                        align_self: Some(Alignment::Baseline),
                        ..Default::default()
                    },
                    ..::core::default::Default::default()
                }
            }
        };
        assert_eq!(style.to_string(), expected.to_string());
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

    #[test]
    fn facade_paths_rewrite_view_and_style_items() -> Result<()> {
        let source = "
            pub view sample(value: u32) { <Node style={value}/> }
            pub style label() {
                layout: LayoutStyle {
                    align_items: Alignment::Baseline,
                    ..Default::default()
                }
            }
        ";
        let core: Path = syn::parse_str("::oxiview")?;
        let style: Path = syn::parse_str("::oxiview::style")?;
        let from_paths =
            (|input: ParseStream<'_>| module_with_paths(input, &core, &style, &mut |_| {}))
                .parse_str(source)?;
        let from_directive = module.parse_str(&format!("crate = ::oxiview; {source}"))?;
        let expected = quote! {
            pub fn sample(value: u32) -> ::oxiview::View {
                ::oxiview::node().style(value)
            }
            pub fn label() -> ::oxiview::style::Style {
                ::oxiview::style::Style {
                    layout: LayoutStyle {
                        align_items: Alignment::Baseline,
                        ..Default::default()
                    },
                    ..::core::default::Default::default()
                }
            }
        };
        assert_eq!(from_paths.to_string(), expected.to_string());
        assert_eq!(from_directive.to_string(), expected.to_string());
        Ok(())
    }

    #[test]
    fn explicit_inner_crate_overrides_the_facade_default() -> Result<()> {
        let core: Path = syn::parse_str("::oxiview")?;
        let style: Path = syn::parse_str("::oxiview::style")?;
        let named = (|input: ParseStream<'_>| module_with_paths(input, &core, &style, &mut |_| {}))
            .parse_str("pub view sample() { crate = ::custom; <Node/> }")?;
        let expected = quote!(
            pub fn sample() -> ::custom::View {
                ::custom::node()
            }
        );
        assert_eq!(named.to_string(), expected.to_string());

        let fragment = (|input: ParseStream<'_>| ViewInput::parse_with_default_core(input, &core))
            .parse_str("crate = ::custom; <Node/>")
            .and_then(view::expand)?;
        assert_eq!(fragment.to_string(), quote!(::custom::node()).to_string());

        let inherited = (|input: ParseStream<'_>| ViewInput::parse_with_default_core(input, &core))
            .parse_str("<Node/>")
            .and_then(view::expand)?;
        assert_eq!(inherited.to_string(), quote!(::oxiview::node()).to_string());
        Ok(())
    }

    #[test]
    fn include_accepts_a_file_literal_or_a_facade_prefix() -> Result<()> {
        let plain: IncludeInput = syn::parse_str(r#""sample.oxi""#)?;
        assert_eq!(plain.name.value(), "sample.oxi");
        assert_eq!(
            plain.core.to_token_stream().to_string(),
            quote!(::oxiview_core).to_string()
        );
        assert_eq!(
            plain.style.to_token_stream().to_string(),
            quote!(::oxiview_style).to_string()
        );

        let facade: IncludeInput = syn::parse_str(r#"crate = ::oxiview; "sample.oxi""#)?;
        assert_eq!(facade.name.value(), "sample.oxi");
        assert_eq!(
            facade.core.to_token_stream().to_string(),
            quote!(::oxiview).to_string()
        );
        assert_eq!(
            facade.style.to_token_stream().to_string(),
            quote!(::oxiview::style).to_string()
        );

        let missing_eq = syn::parse_str::<IncludeInput>(r#"crate ::oxiview; "sample.oxi""#);
        assert!(matches!(missing_eq, Err(error) if error.to_string().contains("crate = path")));
        assert!(syn::parse_str::<IncludeInput>(r#"crate = ::oxiview "sample.oxi""#).is_err());
        assert!(syn::parse_str::<IncludeInput>("crate = ::oxiview;").is_err());
        assert!(syn::parse_str::<IncludeInput>(r#""sample.oxi" extra"#).is_err());
        Ok(())
    }

    #[test]
    fn mixed_module_preserves_rust_items_attributes_and_generic_view_signature() -> Result<()> {
        let generated = module.parse_str(
            r#"
            use crate::model::Props;
            struct Model<T>(T);
            fn helper<T>(value: T) -> T { value }
            /// Renders a panel.
            #[allow(non_snake_case)]
            pub view Panel<T>(value: T) where T: Into<Props> {
                let p = helper(value).into();
                <Control props={p}/>
            }
            "#,
        )?;
        let expected = quote! {
            use crate::model::Props;
            struct Model<T>(T);
            fn helper<T>(value: T) -> T { value }
            #[doc = " Renders a panel."]
            #[allow(non_snake_case)]
            pub fn Panel<T>(value: T) -> ::oxiview_core::View where T: Into<Props> {
                let p = helper(value).into();
                ::oxiview_core::component(move || ::core::result::Result::Ok(Control(p)))
            }
        };
        assert_eq!(generated.to_string(), expected.to_string());
        Ok(())
    }

    #[test]
    fn styles_preserve_explicit_spread_and_default_only_when_omitted() -> Result<()> {
        let generated = module.parse_str(
            r#"
            crate = ::oxiview;
            #[allow(unused)]
            pub style card(base: Style) { layout: LayoutStyle { width: 1 }, ..base }
            pub style default_card() { layout: LayoutStyle { width: 2 } }
            pub style empty() {}
            "#,
        )?;
        let expected = quote! {
            #[allow(unused)]
            pub fn card(base: Style) -> ::oxiview::style::Style {
                ::oxiview::style::Style { layout: LayoutStyle { width: 1 }, ..base }
            }
            pub fn default_card() -> ::oxiview::style::Style {
                ::oxiview::style::Style {
                    layout: LayoutStyle { width: 2 },
                    ..::core::default::Default::default()
                }
            }
            pub fn empty() -> ::oxiview::style::Style {
                ::oxiview::style::Style { ..::core::default::Default::default() }
            }
        };
        assert_eq!(generated.to_string(), expected.to_string());
        Ok(())
    }

    #[test]
    fn inner_crate_override_does_not_change_sibling_items() -> Result<()> {
        let generated = module.parse_str(
            r#"
            crate = ::oxiview;
            view first() { crate = crate::ui; <Node/> }
            view second() { <node/> }
            style third() { ..base }
            "#,
        )?;
        let expected = quote! {
            fn first() -> crate::ui::View { crate::ui::node() }
            fn second() -> ::oxiview::View { ::oxiview::node() }
            fn third() -> ::oxiview::style::Style { ::oxiview::style::Style { ..base } }
        };
        assert_eq!(generated.to_string(), expected.to_string());
        Ok(())
    }

    #[test]
    fn rejects_non_field_style_bodies_trailing_tokens_and_bad_directives() {
        for source in [
            "style card() { make_style() }",
            "style card() { width: 1; extra }",
            "style card() { .. }",
            "view demo() { <Node/>; trailing }",
            "crate = ::oxiview view demo() { <Node/> }",
            "view demo() { crate = ; <Node/> }",
        ] {
            assert!(module.parse_str(source).is_err(), "accepted {source:?}");
        }
        let trailing = module.parse_str("view demo() { <Node/> <Node/> }");
        assert!(matches!(trailing, Err(error) if error.to_string().contains("expects one root")));
    }
}
