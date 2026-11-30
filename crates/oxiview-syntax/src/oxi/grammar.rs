//! Parses module items once for both macro expansion and source tooling.

use crate::view::ViewInput;
use proc_macro2::TokenStream;
use quote::{ToTokens, quote};
use syn::{
    Attribute, ExprStruct, FnArg, Generics, Ident, Item, Path, Result, Stmt, Token, Visibility,
    WhereClause, braced, parenthesized,
    parse::{Parse, ParseStream, discouraged::Speculative},
    punctuated::Punctuated,
    token::{Brace, Paren},
};

mod keyword {
    syn::custom_keyword!(view);
    syn::custom_keyword!(style);
}

pub(crate) enum ModuleItem {
    Rust(Box<Item>),
    Named(Box<NamedItem>),
}

pub(crate) struct NamedItem {
    pub(crate) signature: Signature,
    pub(crate) braces: Brace,
    pub(crate) body: Body,
}

pub(crate) struct Signature {
    pub(crate) attrs: Vec<Attribute>,
    pub(crate) visibility: Visibility,
    pub(crate) keyword: Ident,
    pub(crate) name: Ident,
    pub(crate) generics: Generics,
    pub(crate) parens: Paren,
    pub(crate) args: Punctuated<FnArg, Token![,]>,
    pub(crate) where_clause: Option<WhereClause>,
}

pub(crate) enum Body {
    View(ViewBody),
    Style(ExprStruct),
}

pub(crate) struct ViewBody {
    pub(crate) setup: Vec<Stmt>,
    pub(crate) view: ViewInput,
}

impl ModuleItem {
    pub(crate) fn parse(input: ParseStream<'_>, core: &Path, style: &Path) -> Result<Self> {
        let ahead = input.fork();
        let attrs = ahead.call(Attribute::parse_outer)?;
        let visibility: Visibility = ahead.parse()?;
        let is_view = ahead.peek(keyword::view);
        if !(is_view || ahead.peek(keyword::style)) || !ahead.peek2(Ident) {
            return input.parse().map(Box::new).map(Self::Rust);
        }
        input.advance_to(&ahead);
        let keyword = input.parse()?;
        let name = input.parse()?;
        let generics = input.parse()?;
        let args;
        let parens = parenthesized!(args in input);
        let args = args.parse_terminated(FnArg::parse, Token![,])?;
        let where_clause = input.parse()?;
        let signature = Signature {
            attrs,
            visibility,
            keyword,
            name,
            generics,
            parens,
            args,
            where_clause,
        };
        let body;
        let braces = braced!(body in input);
        let body = if is_view {
            Body::View(ViewBody::parse(&body, core)?)
        } else {
            // The synthetic path and outer braces let syn parse the same Rust
            // field syntax as the emitted Style literal. Field spans stay original.
            let fields: TokenStream = body.parse()?;
            let literal: ExprStruct = syn::parse2(quote!(#style::Style { #fields }))?;
            if literal.dot2_token.is_some() && literal.rest.is_none() {
                return Err(body.error("expected a base style after `..`"));
            }
            Body::Style(literal)
        };
        Ok(Self::Named(Box::new(NamedItem {
            signature,
            braces,
            body,
        })))
    }
}

impl ViewBody {
    fn parse(body: ParseStream<'_>, core: &Path) -> Result<Self> {
        let mut setup = Vec::new();
        while !body.is_empty() {
            // A block statement or a qualified Rust call can start like a view root.
            let ahead = body.fork();
            let statement = ahead.parse::<Stmt>();
            let starts_view = body.peek(Token![<])
                || body.peek(syn::token::Brace)
                || (body.peek(Token![crate]) && body.peek2(Token![=]));
            if starts_view && (statement.is_err() || ahead.is_empty()) {
                let view = ViewInput::parse_with_default_core(body, core)?;
                return Ok(Self { setup, view });
            }
            setup.push(statement?);
            body.advance_to(&ahead);
        }
        Err(body.error("expected a root view after the setup statements"))
    }
}

pub(super) fn expand_style(mut literal: ExprStruct) -> Result<TokenStream> {
    if literal.rest.is_none() {
        if !literal.fields.is_empty() && !literal.fields.trailing_punct() {
            literal.fields.push_punct(Default::default());
        }
        literal.dot2_token = Some(Default::default());
        literal.rest = Some(syn::parse2(quote!(::core::default::Default::default()))?);
    }
    Ok(literal.into_token_stream())
}
