//! Interprets source attributes shared by the Rust rules.

use syn::{
    Attribute, Expr, ExprLit, FnArg, ForeignItem, GenericParam, ImplItem, Item, Lit, Meta, Token,
    TraitItem, punctuated::Punctuated,
};

pub(super) fn public(vis: &syn::Visibility) -> bool {
    matches!(vis, syn::Visibility::Public(_))
}

pub(super) fn value(attr: &Attribute, name: &str) -> Option<String> {
    attr.path()
        .is_ident(name)
        .then(|| string_value(&attr.meta))
        .flatten()
}

fn string_value(meta: &Meta) -> Option<String> {
    let Meta::NameValue(value) = meta else {
        return None;
    };
    let Expr::Lit(ExprLit {
        lit: Lit::Str(text),
        ..
    }) = &value.value
    else {
        return None;
    };
    Some(text.value())
}

fn arguments(list: &syn::MetaList) -> Option<Punctuated<Meta, Token![,]>> {
    list.parse_args_with(Punctuated::parse_terminated).ok()
}

pub(super) fn excuses_sleep(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        let Meta::List(list) = &attr.meta else { return false };
        if !list.path.is_ident("expect") {
            return false;
        }
        arguments(list).is_some_and(|args| {
            args.iter().any(|arg| matches!(arg, Meta::Path(path)
                if path.segments.len() == 2 && path.segments[0].ident == "clippy" && path.segments[1].ident == "disallowed_methods"))
                && args.iter().any(|arg| arg.path().is_ident("reason")
                    && string_value(arg).is_some_and(|reason| !reason.trim().is_empty()))
        })
    })
}

pub(super) fn test_only(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        if attr.path().is_ident("test") {
            return true;
        }
        let Meta::List(list) = &attr.meta else {
            return false;
        };
        list.path.is_ident("cfg")
            && list
                .parse_args::<Meta>()
                .ok()
                .and_then(|meta| without_test(&meta))
                == Some(false)
    })
}

// Unknown target and feature predicates cannot prove that an item is absent
// from production. In particular, any(test, feature = "...") remains in scope.
fn without_test(meta: &Meta) -> Option<bool> {
    match meta {
        Meta::Path(path) if path.is_ident("test") => Some(false),
        Meta::List(list) => {
            let args = arguments(list)?;
            if list.path.is_ident("not") {
                return without_test(args.first()?).map(|value| !value);
            }
            let is_all = list.path.is_ident("all");
            if !is_all && !list.path.is_ident("any") {
                return None;
            }
            let mut result = Some(is_all);
            for arg in &args {
                let value = without_test(arg);
                if value == Some(!is_all) {
                    return value;
                }
                if value.is_none() {
                    result = None;
                }
            }
            result
        }
        _ => None,
    }
}

pub(super) fn item(node: &Item) -> &[Attribute] {
    match node {
        Item::Const(node) => &node.attrs,
        Item::Enum(node) => &node.attrs,
        Item::ExternCrate(node) => &node.attrs,
        Item::Fn(node) => &node.attrs,
        Item::ForeignMod(node) => &node.attrs,
        Item::Impl(node) => &node.attrs,
        Item::Macro(node) => &node.attrs,
        Item::Mod(node) => &node.attrs,
        Item::Static(node) => &node.attrs,
        Item::Struct(node) => &node.attrs,
        Item::Trait(node) => &node.attrs,
        Item::TraitAlias(node) => &node.attrs,
        Item::Type(node) => &node.attrs,
        Item::Union(node) => &node.attrs,
        Item::Use(node) => &node.attrs,
        _ => &[],
    }
}

pub(super) fn impl_item(node: &ImplItem) -> &[Attribute] {
    match node {
        ImplItem::Const(node) => &node.attrs,
        ImplItem::Fn(node) => &node.attrs,
        ImplItem::Type(node) => &node.attrs,
        ImplItem::Macro(node) => &node.attrs,
        _ => &[],
    }
}

pub(super) fn trait_item(node: &TraitItem) -> &[Attribute] {
    match node {
        TraitItem::Const(node) => &node.attrs,
        TraitItem::Fn(node) => &node.attrs,
        TraitItem::Type(node) => &node.attrs,
        TraitItem::Macro(node) => &node.attrs,
        _ => &[],
    }
}

pub(super) fn expr(node: &Expr) -> &[Attribute] {
    match node {
        Expr::Array(node) => &node.attrs,
        Expr::Assign(node) => &node.attrs,
        Expr::Async(node) => &node.attrs,
        Expr::Await(node) => &node.attrs,
        Expr::Binary(node) => &node.attrs,
        Expr::Block(node) => &node.attrs,
        Expr::Break(node) => &node.attrs,
        Expr::Call(node) => &node.attrs,
        Expr::Cast(node) => &node.attrs,
        Expr::Closure(node) => &node.attrs,
        Expr::Const(node) => &node.attrs,
        Expr::Continue(node) => &node.attrs,
        Expr::Field(node) => &node.attrs,
        Expr::ForLoop(node) => &node.attrs,
        Expr::Group(node) => &node.attrs,
        Expr::If(node) => &node.attrs,
        Expr::Index(node) => &node.attrs,
        Expr::Infer(node) => &node.attrs,
        Expr::Let(node) => &node.attrs,
        Expr::Lit(node) => &node.attrs,
        Expr::Loop(node) => &node.attrs,
        Expr::Macro(node) => &node.attrs,
        Expr::Match(node) => &node.attrs,
        Expr::MethodCall(node) => &node.attrs,
        Expr::Paren(node) => &node.attrs,
        Expr::Path(node) => &node.attrs,
        Expr::Range(node) => &node.attrs,
        Expr::RawAddr(node) => &node.attrs,
        Expr::Reference(node) => &node.attrs,
        Expr::Repeat(node) => &node.attrs,
        Expr::Return(node) => &node.attrs,
        Expr::Struct(node) => &node.attrs,
        Expr::Try(node) => &node.attrs,
        Expr::TryBlock(node) => &node.attrs,
        Expr::Tuple(node) => &node.attrs,
        Expr::Unary(node) => &node.attrs,
        Expr::Unsafe(node) => &node.attrs,
        Expr::While(node) => &node.attrs,
        Expr::Yield(node) => &node.attrs,
        _ => &[],
    }
}

pub(super) fn foreign_item(node: &ForeignItem) -> &[Attribute] {
    match node {
        ForeignItem::Fn(node) => &node.attrs,
        ForeignItem::Static(node) => &node.attrs,
        ForeignItem::Type(node) => &node.attrs,
        ForeignItem::Macro(node) => &node.attrs,
        _ => &[],
    }
}

pub(super) fn fn_arg(node: &FnArg) -> &[Attribute] {
    match node {
        FnArg::Receiver(node) => &node.attrs,
        FnArg::Typed(node) => &node.attrs,
    }
}

pub(super) fn generic_param(node: &GenericParam) -> &[Attribute] {
    match node {
        GenericParam::Lifetime(node) => &node.attrs,
        GenericParam::Type(node) => &node.attrs,
        GenericParam::Const(node) => &node.attrs,
    }
}
