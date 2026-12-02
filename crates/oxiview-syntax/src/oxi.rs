//! Loads and expands external .oxi sources with the compiler grammar.

use crate::view::{self, ViewInput};
use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, quote, quote_spanned};
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path as FilePath, PathBuf},
};
use syn::{
    LitStr, Path, Result, Token,
    parse::{Parse, ParseStream, Parser},
};

mod diagnostics;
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
/// Accepts a package-relative source literal, optionally followed by a comma and
/// a package-relative theme literal. The caller resolves roles from that explicit
/// theme. A leading `crate = path;` sets the default Builder path.
/// The plain form uses `::oxiview_core` and `::oxiview_style`. The facade form
/// uses `path` for views and `path::style` for styles. An explicit
/// `crate = ...;` inside the file overrides that default for the views it covers.
pub fn include(
    input: proc_macro::TokenStream,
    kind: Source,
    read_roles: fn(&FilePath) -> std::result::Result<BTreeSet<String>, String>,
) -> proc_macro::TokenStream {
    syn::parse(input)
        .and_then(|request: IncludeInput| expand_file(&request, kind, read_roles))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

struct IncludeInput {
    name: LitStr,
    theme: Option<LitStr>,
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
        let theme = if input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
            Some(input.parse()?)
        } else {
            None
        };
        if !input.is_empty() {
            return Err(input.error("unexpected tokens after the included file paths"));
        }
        Ok(Self {
            name,
            theme,
            core,
            style,
        })
    }
}

pub(crate) fn parse_include_paths(mac: &syn::Macro) -> Result<(LitStr, Option<LitStr>)> {
    mac.parse_body::<IncludeInput>()
        .map(|input| (input.name, input.theme))
}

fn expand_file(
    request: &IncludeInput,
    kind: Source,
    read_roles: fn(&FilePath) -> std::result::Result<BTreeSet<String>, String>,
) -> Result<TokenStream> {
    let name = &request.name;
    let relative = name.value();
    let dir = env::var_os("CARGO_MANIFEST_DIR")
        .ok_or_else(|| syn::Error::new(name.span(), "expected a Cargo package directory"))?;
    let dir = PathBuf::from(dir);
    let path = dir.join(&relative);
    if path.extension().is_none_or(|ext| ext != "oxi") {
        return Err(syn::Error::new(name.span(), "expected an .oxi source file"));
    }
    let source = fs::read_to_string(&path)
        .map_err(|error| syn::Error::new(name.span(), format!("{relative}: {error}")))?;
    let theme = request
        .theme
        .as_ref()
        .map(|theme| {
            let path = dir.join(theme.value());
            let roles = read_roles(&path).map_err(|error| {
                syn::Error::new(theme.span(), format!("{}: {error}", theme.value()))
            })?;
            let path = path.to_str().ok_or_else(|| {
                syn::Error::new(theme.span(), "the theme path must be valid UTF-8")
            })?;
            Ok::<_, syn::Error>((roles, quote!(let _ = ::core::include_bytes!(#path);)))
        })
        .transpose()?;
    let roles = theme.as_ref().map(|(roles, _)| roles);
    let core = &request.core;
    let generated = match kind {
        Source::Module => (|input: ParseStream<'_>| {
            module_with_paths(input, core, &request.style, roles, &mut |_| {})
        })
        .parse_str(&source),
        Source::Fragment => {
            (|input: ParseStream<'_>| ViewInput::parse_with_default_core(input, core))
                .parse_str(&source)
                .and_then(|view| view::expand_with_roles(view, roles))
        }
    }
    .map_err(|error| {
        diagnostics::file_error(&source, kind, roles, &relative, name.span(), error)
    })?;
    let theme_dependency = theme.map(|(_, dependency)| dependency);
    let path = path
        .to_str()
        .ok_or_else(|| syn::Error::new(name.span(), "the Cargo source path must be valid UTF-8"))?;
    // This anonymous const registers the source in rustc's dep-info. Its value
    // is unit, so the application has no template payload or runtime load.
    let dependency = quote!(
        const _: () = {
            let _ = ::core::include_bytes!(#path);
            #theme_dependency
        };
    );
    Ok(match kind {
        Source::Module => quote!(#dependency #generated),
        Source::Fragment => quote!({ #dependency #generated }),
    })
}

#[cfg(test)]
pub(crate) fn module(input: ParseStream<'_>) -> Result<TokenStream> {
    module_with_views(input, &mut |_| {})
}

pub(crate) fn module_with_views(
    input: ParseStream<'_>,
    observe: &mut impl FnMut(&ViewInput),
) -> Result<TokenStream> {
    module_with_paths(input, &default_core()?, &default_style()?, None, observe)
}

pub(crate) fn module_with_paths(
    input: ParseStream<'_>,
    core: &Path,
    style: &Path,
    roles: Option<&BTreeSet<String>>,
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
                        let root = view::expand_with_roles(body.view, roles)?;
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
