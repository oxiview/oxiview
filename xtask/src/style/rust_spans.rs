//! Reads tracing macro prefixes and validates literal span names.

use proc_macro2::Span;
use syn::{
    Expr, LitStr, Macro, Token,
    parse::{ParseStream, Parser},
};

use super::super::snake_case;

pub(super) fn domain(crate_name: &str) -> Option<&'static str> {
    match crate_name {
        "oxiview-platform"
        | "oxiview-platform-macos"
        | "oxiview-platform-windows"
        | "oxiview-platform-headless" => Some("platform"),
        "oxiview-window" => Some("window"),
        "oxiview-app" => Some("app"),
        "oxiview-reactive" => Some("reactive"),
        "oxiview-core" => Some("ui"),
        "oxiview-style" => Some("style"),
        "oxiview-layout" => Some("layout"),
        "oxiview-text" => Some("text"),
        "oxiview-widgets" | "oxiview-widgets-extra" | "oxiview-luminous" => Some("widgets"),
        "oxiview-scene" => Some("scene"),
        "oxiview-render-cpu" | "oxiview-render-wgpu" => Some("render"),
        _ => None,
    }
}

pub(super) fn invalid_span(mac: &Macro, domain: &str) -> Option<(Span, String)> {
    let name = mac.path.segments.last()?.ident.to_string();
    if !matches!(
        name.as_str(),
        "info_span" | "debug_span" | "trace_span" | "warn_span" | "error_span" | "span"
    ) {
        return None;
    }
    let parser = |input: ParseStream<'_>| {
        while input.peek(syn::Ident) && input.peek2(Token![:]) && !input.peek2(Token![::]) {
            let key = input.parse::<syn::Ident>()?;
            if key != "target" && key != "parent" {
                return Ok(None);
            }
            input.parse::<Token![:]>()?;
            input.parse::<Expr>()?;
            input.parse::<Token![,]>()?;
        }
        if name == "span" {
            input.parse::<Expr>()?;
            input.parse::<Token![,]>()?;
        }
        let literal = input.parse::<LitStr>().ok();
        input.parse::<proc_macro2::TokenStream>()?;
        Ok(literal)
    };
    let literal = parser.parse2(mac.tokens.clone()).ok().flatten()?;
    let value = literal.value();
    if value
        .split_once('.')
        .is_some_and(|(prefix, operation)| prefix == domain && snake_case(operation))
    {
        return None;
    }
    Some((
        literal.span(),
        format!("span {value:?} must match {domain}.<snake_case_operation>"),
    ))
}
