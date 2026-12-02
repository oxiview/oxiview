//! Checks literal theme roles before lowering while leaving Rust expressions to rustc.

use super::ast::{Attribute, Node, builtin};
use std::collections::BTreeSet;
use syn::{Expr, Lit, LitStr, ext::IdentExt};

pub(crate) enum Issue {
    Format,
    Unknown,
}

pub(crate) fn validate(root: &Node, roles: Option<&BTreeSet<String>>) -> syn::Result<()> {
    let mut errors: Option<syn::Error> = None;
    visit(root, roles, &mut |_, _, error| match &mut errors {
        Some(errors) => errors.combine(error),
        None => errors = Some(error),
    });
    errors.map_or(Ok(()), Err)
}

pub(crate) fn visit(
    node: &Node,
    roles: Option<&BTreeSet<String>>,
    report: &mut impl FnMut(Issue, &LitStr, syn::Error),
) {
    if let Node::Element {
        tag,
        attributes,
        children,
        ..
    } = node
    {
        if builtin(tag) {
            for attr in attributes {
                check_attribute(attr, roles, report);
            }
        }
        for child in children {
            visit(child, roles, report);
        }
    }
}

pub(crate) fn check_attribute(
    attribute: &Attribute,
    roles: Option<&BTreeSet<String>>,
    report: &mut impl FnMut(Issue, &LitStr, syn::Error),
) {
    let name = attribute.name.unraw();
    let check = |literal: &LitStr| {
        let value = literal.value();
        if !valid_role(&value) {
            report(
                Issue::Format,
                literal,
                syn::Error::new(
                    literal.span(),
                    format!(
                        "invalid {name} role {value:?}: use lowercase ASCII letters, digits, or hyphens, starting and ending with a letter or digit"
                    ),
                ),
            );
        } else if roles.is_some_and(|roles| !roles.contains(&value)) {
            report(
                Issue::Unknown,
                literal,
                syn::Error::new(
                    literal.span(),
                    format!("unknown {name} role {value:?} in the associated theme"),
                ),
            );
        }
    };
    let value = ungroup(&attribute.value);
    if name == "theme_variant"
        && let Expr::Tuple(pair) = value
    {
        pair.elems.iter().filter_map(literal).for_each(check);
    } else if name == "theme_type" || name == "theme_variant" {
        literal(value).into_iter().for_each(check);
    }
}

fn valid_role(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.first().is_some_and(u8::is_ascii_alphanumeric)
        && bytes.last().is_some_and(u8::is_ascii_alphanumeric)
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

fn literal(expr: &Expr) -> Option<&LitStr> {
    if let Expr::Lit(expr) = ungroup(expr)
        && let Lit::Str(lit) = &expr.lit
    {
        Some(lit)
    } else {
        None
    }
}

fn ungroup(mut expr: &Expr) -> &Expr {
    loop {
        expr = match expr {
            Expr::Paren(paren) => &paren.expr,
            Expr::Group(group) => &group.expr,
            _ => return expr,
        };
    }
}
