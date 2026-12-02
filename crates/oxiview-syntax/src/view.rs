//! Parses retained view markup and lowers it to Rust Builder calls.

use proc_macro2::{Span, TokenStream, extra::DelimSpan};
use quote::{ToTokens, quote, quote_spanned};
use std::collections::BTreeSet;
use syn::{
    Expr, Ident, Path, Result, Stmt, Token, braced,
    ext::IdentExt,
    parse::{Parse, ParseStream},
    spanned::Spanned,
};

pub(crate) mod ast;
pub(crate) mod roles;
pub(crate) use ast::ViewInput;
use ast::{Attribute, Node, builtin};

impl ViewInput {
    /// Parses one view root.
    ///
    /// An explicit leading `crate = path;` selects that path. Otherwise the
    /// caller-supplied `default_core` is used (`::oxiview_core` for `view!`).
    pub(crate) fn parse_with_default_core(
        input: ParseStream<'_>,
        default_core: &Path,
    ) -> Result<Self> {
        let directive = if input.peek(Token![crate]) {
            let start = input.parse::<Token![crate]>()?.span;
            input.parse::<Token![=]>()?;
            let path = Path::parse_mod_style(input)?;
            let end = input.parse::<Token![;]>()?.span;
            Some(crate::oxi::CrateDirective { path, start, end })
        } else {
            None
        };
        let core = directive
            .as_ref()
            .map_or_else(|| default_core.clone(), |d| d.path.clone());
        let root = parse_node(input, 0)?;
        if !input.is_empty() {
            return Err(input.error("view! expects one root; wrap siblings in a Node"));
        }
        Ok(Self {
            core,
            root,
            directive,
        })
    }
}

impl Parse for ViewInput {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let default_core = syn::parse2(quote!(::oxiview_core))?;
        Self::parse_with_default_core(input, &default_core)
    }
}
fn expression(input: ParseStream<'_>) -> Result<(Expr, DelimSpan, bool)> {
    let content;
    let brace_token = braced!(content in input);
    let mut stmts = content.call(syn::Block::parse_within)?;
    if stmts.len() == 1
        && let Some(Stmt::Expr(expr, None)) = stmts.first()
    {
        return Ok((expr.clone(), brace_token.span, false));
    }
    Ok((
        Expr::Block(syn::ExprBlock {
            attrs: Vec::new(),
            label: None,
            block: syn::Block {
                brace_token,
                stmts: std::mem::take(&mut stmts),
            },
        }),
        brace_token.span,
        true,
    ))
}
fn parse_node(input: ParseStream<'_>, depth: usize) -> Result<Node> {
    if depth >= 64 {
        return Err(input.error("view! nesting exceeds 64 levels"));
    }
    if input.peek(syn::token::Brace) {
        let (expr, braces, _) = expression(input)?;
        return Ok(Node::Expression(Box::new(expr), braces));
    }
    if !input.peek(Token![<]) {
        return Err(input.error("expected a view tag or a Rust {expression} child"));
    }
    let start = input.parse::<Token![<]>()?.span;
    let tag = Path::parse_mod_style(input)?;
    let mut attributes = Vec::new();
    let mut names = BTreeSet::new();
    while !input.peek(Token![>]) && !input.peek(Token![/]) {
        let name: Ident = input.parse()?;
        if !names.insert(name.to_string()) {
            return Err(syn::Error::new(name.span(), "duplicate view property"));
        }
        input.parse::<Token![=]>()?;
        if !input.peek(syn::token::Brace) {
            return Err(input.error("view property values must be Rust expressions in braces"));
        }
        let (value, braces, statement_block) = expression(input)?;
        attributes.push(Attribute {
            name,
            value,
            braces,
            statement_block,
        });
    }
    if input.peek(Token![/]) {
        input.parse::<Token![/]>()?;
        let end = input.parse::<Token![>]>()?.span;
        return Ok(Node::Element {
            tag,
            closing: None,
            attributes,
            children: Vec::new(),
            start,
            end,
            opening_end: end,
            closing_start: None,
        });
    }
    let opening_end = input.parse::<Token![>]>()?.span;
    let mut children = Vec::new();
    let (closing, closing_start, end) = loop {
        if input.is_empty() {
            return Err(syn::Error::new_spanned(
                &tag,
                format!("missing closing tag for {}", tag.to_token_stream()),
            ));
        }
        let fork = input.fork();
        if fork.parse::<Token![<]>().is_ok() && fork.peek(Token![/]) {
            let closing_start = input.parse::<Token![<]>()?.span;
            input.parse::<Token![/]>()?;
            let closing = Path::parse_mod_style(input)?;
            if closing.to_token_stream().to_string() != tag.to_token_stream().to_string() {
                return Err(syn::Error::new_spanned(
                    closing,
                    format!("closing tag does not match {}", tag.to_token_stream()),
                ));
            }
            let end = input.parse::<Token![>]>()?.span;
            break (closing.span(), closing_start, end);
        }
        children.push(parse_node(input, depth + 1)?);
    };
    Ok(Node::Element {
        tag,
        closing: Some(closing),
        attributes,
        children,
        start,
        end,
        opening_end,
        closing_start: Some(closing_start),
    })
}
pub(crate) fn expand(input: ViewInput) -> Result<TokenStream> {
    expand_with_roles(input, None)
}

pub(crate) fn expand_with_roles(
    input: ViewInput,
    roles: Option<&BTreeSet<String>>,
) -> Result<TokenStream> {
    roles::validate(&input.root, roles)?;
    expand_node(input.root, &input.core)
}
fn expand_node(node: Node, core: &Path) -> Result<TokenStream> {
    match node {
        Node::Expression(expression, _) => Ok(quote!(#expression)),
        Node::Element {
            tag,
            attributes,
            children,
            ..
        } => {
            let mut result = if builtin(&tag) {
                let mut result = quote_spanned!(tag.span()=>#core::node());
                for attribute in attributes {
                    let method = attribute.name;
                    let value = attribute.value;
                    result = if method.unraw() == "theme_variant" {
                        expand_variant(result, &method, value)
                    } else {
                        quote_spanned!(method.span()=>#result.#method(#value))
                    };
                }
                result
            } else {
                let mut props = None;
                for attribute in attributes {
                    validate_component_property(&attribute.name)?;
                    props = Some(attribute.value);
                }
                let call = if let Some(props) = props {
                    quote!(#tag(#props))
                } else {
                    quote!(#tag())
                };
                quote_spanned!(tag.span()=>#core::component(move || ::core::result::Result::Ok(#call)))
            };
            for child in children {
                let child = expand_node(child, core)?;
                result = quote!(#result.child(#child));
            }
            Ok(result)
        }
    }
}

fn expand_variant(receiver: TokenStream, method: &Ident, value: Expr) -> TokenStream {
    if let Expr::Tuple(pair) = &value
        && pair.attrs.is_empty()
        && pair.elems.len() == 2
    {
        let args = &pair.elems;
        return quote!(#receiver.#method(#args));
    }
    // Matching evaluates the receiver and pair once, in call order, and keeps
    // borrowed argument temporaries alive through the method call.
    let [node, base, variant] = ["__oxi_node", "__oxi_base", "__oxi_variant"]
        .map(|name| Ident::new(name, Span::mixed_site()));
    quote!(match (#receiver, #value) {
        (#node, (#base, #variant)) => #node.#method(#base, #variant)
    })
}

pub(crate) fn validate_component_property(name: &Ident) -> Result<()> {
    if name == "props" {
        Ok(())
    } else {
        Err(syn::Error::new(
            name.span(),
            "component tags accept props={...}; Node properties belong on the component's returned Builder",
        ))
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
