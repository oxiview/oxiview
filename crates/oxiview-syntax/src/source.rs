//! Source-backed grammar and trivia shared by the formatter and linter.

mod lex;

use crate::{
    Problem, Source,
    oxi::{
        self, CrateDirective,
        grammar::{Body, ModuleItem},
    },
    view::{
        self, ViewInput,
        ast::{Node, builtin},
    },
};
pub(crate) use lex::{Lexeme, LexemeKind};
use proc_macro2::{Span, TokenStream};
use std::ops::Range;
use syn::{
    Token,
    parse::{ParseStream, Parser},
};

pub(crate) struct Text<'a> {
    pub(crate) source: &'a str,
    lexemes: Vec<Lexeme>,
}

pub(crate) enum Document {
    Module(Module),
    Fragment(ViewInput),
}

pub(crate) struct Module {
    pub(crate) directive: Option<CrateDirective>,
    pub(crate) items: Vec<ModuleItem>,
}

impl Document {
    pub(crate) fn visit_views(&self, mut visit: impl FnMut(&ViewInput)) {
        match self {
            Self::Fragment(view) => visit(view),
            Self::Module(module) => {
                for item in &module.items {
                    if let ModuleItem::Named(item) = item
                        && let Body::View(body) = &item.body
                    {
                        visit(&body.view);
                    }
                }
            }
        }
    }
}

impl<'a> Text<'a> {
    pub(crate) fn new(source: &'a str) -> Self {
        Self {
            source,
            lexemes: lex::scan(source),
        }
    }

    pub(crate) fn parse(&self, kind: Source) -> Result<Document, Problem> {
        if let Some(unclosed) = self
            .lexemes
            .iter()
            .find(|l| l.kind == LexemeKind::UnclosedBlock)
        {
            return Err(self.problem(unclosed.range.clone(), "unclosed block comment"));
        }
        let tokens: TokenStream = self
            .source
            .parse()
            .map_err(|error: proc_macro2::LexError| {
                self.problem(error.span().byte_range(), error.to_string())
            })?;
        let parsed = match kind {
            Source::Module => parse_module.parse2(tokens).map(Document::Module),
            Source::Fragment => syn::parse2::<ViewInput>(tokens)
                .and_then(|view| {
                    validate_node(&view.root)?;
                    Ok(view)
                })
                .map(Document::Fragment),
        };
        parsed.map_err(|error| {
            let message = error.to_string();
            let range = error.span().byte_range();
            let range = if range.is_empty() && message.contains("end of input") {
                self.source.len()..self.source.len()
            } else {
                range
            };
            self.problem(range, message)
        })
    }

    pub(crate) fn slice(&self, range: Range<usize>) -> &'a str {
        self.source.get(range).unwrap_or_default()
    }

    pub(crate) fn problem(&self, range: Range<usize>, message: impl Into<String>) -> Problem {
        let end = self.source.len();
        let range = if self.source.get(range.clone()).is_some() {
            range
        } else {
            end..end
        };
        Problem {
            range,
            message: message.into(),
        }
    }

    pub(crate) fn lexemes(&self, range: Range<usize>) -> impl Iterator<Item = &Lexeme> {
        let first = self
            .lexemes
            .partition_point(|lexeme| lexeme.range.end <= range.start);
        self.lexemes
            .iter()
            .skip(first)
            .take_while(move |lexeme| lexeme.range.start < range.end)
    }

    pub(crate) fn comments(&self, range: Range<usize>) -> impl Iterator<Item = &Lexeme> {
        self.lexemes(range)
            .filter(|lexeme| lexeme.kind.is_comment())
    }
}

impl CrateDirective {
    pub(crate) fn extent(&self) -> Range<usize> {
        extent(self.start, self.end)
    }
}

pub(crate) fn extent(first: Span, last: Span) -> Range<usize> {
    first.byte_range().start..last.byte_range().end
}

fn parse_module(input: ParseStream<'_>) -> syn::Result<Module> {
    let directive = (input.peek(Token![crate]) && input.peek2(Token![=]))
        .then(|| oxi::parse_crate_directive(input))
        .transpose()?;
    let (core, style) = if let Some(directive) = &directive {
        (directive.path.clone(), oxi::style_of(&directive.path)?)
    } else {
        (oxi::default_core()?, oxi::default_style()?)
    };
    let mut items = Vec::new();
    while !input.is_empty() {
        let item = ModuleItem::parse(input, &core, &style)?;
        if let ModuleItem::Named(named) = &item
            && let Body::View(body) = &named.body
        {
            validate_node(&body.view.root)?;
        }
        items.push(item);
    }
    Ok(Module { directive, items })
}

fn validate_node(node: &Node) -> syn::Result<()> {
    if let Node::Element {
        tag,
        attributes,
        children,
        ..
    } = node
    {
        if !builtin(tag) {
            for attr in attributes {
                view::validate_component_property(&attr.name)?;
            }
        }
        for child in children {
            validate_node(child)?;
        }
    }
    Ok(())
}
