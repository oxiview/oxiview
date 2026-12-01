//! Loads and expands external .oxi sources with the compiler grammar.

use crate::view::{self, ViewInput};
use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, quote, quote_spanned};
use std::{env, fs, path::PathBuf};
use syn::{
    LitStr, Path, Result, Token,
    parse::{Parse, ParseStream, Parser},
};

pub(crate) mod grammar;
use grammar::{Body, ModuleItem};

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
            let path = parse_crate_directive(input)?.path;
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
        let path = parse_crate_directive(input)?.path;
        let style = style_of(&path)?;
        (path, style)
    } else {
        (core.clone(), style.clone())
    };
    let mut items = TokenStream::new();
    while !input.is_empty() {
        match ModuleItem::parse(input, &core, &style)? {
            ModuleItem::Rust(item) => item.to_tokens(&mut items),
            ModuleItem::Named(item) => {
                let grammar::NamedItem {
                    signature,
                    braces,
                    body,
                } = *item;
                let grammar::Signature {
                    attrs,
                    visibility,
                    keyword,
                    name,
                    generics,
                    args,
                    where_clause,
                    ..
                } = signature;
                let function = quote_spanned!(keyword.span()=> fn);
                let (ty, expression) = match body {
                    Body::View(body) => {
                        let view_core = body.view.core.clone();
                        observe(&body.view);
                        let setup = body.setup;
                        let root = view::expand(body.view)?;
                        (quote!(#view_core::View), quote!(#(#setup)* #root))
                    }
                    Body::Style(literal) => {
                        (quote!(#style::Style), grammar::expand_style(literal)?)
                    }
                };
                let mut block = TokenStream::new();
                braces.surround(&mut block, |tokens| tokens.extend(expression));
                items.extend(quote! {
                    #(#attrs)* #visibility #function #name #generics(#args) -> #ty #where_clause #block
                });
            }
        }
    }
    Ok(items)
}

fn uses_builtin_paths(core: &Path, style: &Path) -> Result<bool> {
    Ok(same_path(core, &default_core()?) && same_path(style, &default_style()?))
}

fn same_path(left: &Path, right: &Path) -> bool {
    left.to_token_stream().to_string() == right.to_token_stream().to_string()
}

pub(crate) fn default_core() -> Result<Path> {
    syn::parse2(quote!(::oxiview_core))
}

pub(crate) fn default_style() -> Result<Path> {
    syn::parse2(quote!(::oxiview_style))
}

pub(crate) fn style_of(core: &Path) -> Result<Path> {
    syn::parse2(quote!(#core::style))
}

pub(crate) struct CrateDirective {
    pub(crate) path: Path,
    pub(crate) start: Span,
    pub(crate) end: Span,
}

pub(crate) fn parse_crate_directive(input: ParseStream<'_>) -> Result<CrateDirective> {
    let crate_token = input.parse::<Token![crate]>()?;
    if !input.peek(Token![=]) {
        return Err(syn::Error::new(
            crate_token.span,
            "expected `crate = path;` before the .oxi file",
        ));
    }
    input.parse::<Token![=]>()?;
    let path = Path::parse_mod_style(input)?;
    let end = input.parse::<Token![;]>()?.span;
    Ok(CrateDirective {
        path,
        start: crate_token.span,
        end,
    })
}

#[cfg(test)]
mod tests;
