//! Abstract syntax tree (AST) for a view expression, with source spans for editor navigation.
//! Both inline `view!` and external `.oxi` views use these nodes; embedded Rust uses syn's AST.

use proc_macro2::{Span, extra::DelimSpan};
use std::ops::Range;
use syn::{Expr, Ident, Path};

pub(crate) struct ViewInput {
    pub(crate) core: Path,
    pub(crate) root: Node,
    pub(crate) directive: Option<crate::oxi::CrateDirective>,
}
pub(crate) struct Attribute {
    pub(crate) name: Ident,
    pub(crate) value: Expr,
    pub(crate) braces: DelimSpan,
    pub(crate) statement_block: bool,
}
pub(crate) enum Node {
    Element {
        tag: Path,
        closing: Option<Span>,
        attributes: Vec<Attribute>,
        children: Vec<Node>,
        // Delimiter spans bound trivia that tokenization discards.
        start: Span,
        end: Span,
        opening_end: Span,
        closing_start: Option<Span>,
    },
    Expression(Box<Expr>, DelimSpan),
}

impl Node {
    pub(crate) fn extent(&self) -> Range<usize> {
        match self {
            Self::Element { start, end, .. } => start.byte_range().start..end.byte_range().end,
            Self::Expression(_, braces) => braces.join().byte_range(),
        }
    }
}

pub(crate) fn builtin(tag: &Path) -> bool {
    tag.segments.len() == 1
        && tag
            .segments
            .first()
            .is_some_and(|s| s.ident == "Node" || s.ident == "node")
}
