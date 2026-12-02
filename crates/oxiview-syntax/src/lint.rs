//! Reports source-level .oxi style violations in original UTF-8 bytes.

use crate::{
    Problem, Source,
    oxi::grammar::{Body, ModuleItem, Signature, ViewBody},
    source::{Document, LexemeKind, Text},
    view::{
        ast::{Node, builtin},
        roles,
    },
};
use std::collections::BTreeSet;
use syn::{Expr, FnArg, Item, Stmt, Type, Visibility, ext::IdentExt, spanned::Spanned};

/// Checks the source-level .oxi style rules for the selected grammar.
///
/// Each diagnostic range is a sliceable UTF-8 byte range in `source`.
/// Comment and file-length checks also run on syntactically incomplete input.
/// Literal role format errors are also compiler diagnostics in [`crate::analyze`].
#[must_use]
pub fn lint_oxi(source: &str, kind: Source) -> Vec<Problem> {
    lint(source, kind, None)
}

/// Checks source rules and literal role names against the embedding application's
/// explicitly associated theme. Dynamic Rust expressions retain their usual semantics.
#[must_use]
pub fn lint_oxi_with_roles(source: &str, kind: Source, roles: &BTreeSet<String>) -> Vec<Problem> {
    lint(source, kind, Some(roles))
}

/// Reports just the well-formed literal roles missing from an explicitly associated
/// theme. Editors can publish these as errors alongside source-level style warnings.
#[must_use]
pub fn unknown_theme_roles(source: &str, kind: Source, roles: &BTreeSet<String>) -> Vec<Problem> {
    let text = Text::new(source);
    let mut problems = Vec::new();
    if let Ok(document) = text.parse(kind) {
        document.visit_views(|view| {
            roles::visit(&view.root, Some(roles), &mut |issue, _, error| {
                if matches!(issue, roles::Issue::Unknown) {
                    problems.push(text.problem(error.span().byte_range(), error.to_string()));
                }
            });
        });
    }
    problems
}

fn lint(source: &str, kind: Source, roles: Option<&BTreeSet<String>>) -> Vec<Problem> {
    let text = Text::new(source);
    let mut lint = Lint {
        text: &text,
        roles,
        problems: Vec::new(),
    };
    lint.lexical();
    match text.parse(kind) {
        Ok(Document::Fragment(view)) => lint.node(&view.root, 1),
        Ok(Document::Module(module)) => {
            for item in module.items {
                match item {
                    ModuleItem::Rust(item) if !matches!(*item, Item::Use(_)) => {
                        lint.report(item.span().byte_range(), "move Rust items to a .rs file");
                    }
                    ModuleItem::Named(item) => {
                        let is_view = matches!(item.body, Body::View(_));
                        lint.signature(&item.signature, is_view);
                        if let Body::View(body) = &item.body {
                            lint.view(body);
                        }
                    }
                    ModuleItem::Rust(_) => {}
                }
            }
        }
        Err(_) => {}
    }
    lint.problems.sort_by(|left, right| {
        (&left.range.start, &left.range.end, &left.message).cmp(&(
            &right.range.start,
            &right.range.end,
            &right.message,
        ))
    });
    lint.problems
}

struct Lint<'a> {
    text: &'a Text<'a>,
    roles: Option<&'a BTreeSet<String>>,
    problems: Vec<Problem>,
}

impl Lint<'_> {
    fn lexical(&mut self) {
        let source = self.text.source;
        for lexeme in self.text.lexemes(0..source.len()) {
            match lexeme.kind {
                LexemeKind::InnerDoc | LexemeKind::UnclosedBlock
                    if ["//!", "/*!"].iter().any(|marker| {
                        self.text.slice(lexeme.range.clone()).starts_with(marker)
                    }) =>
                {
                    self.report(
                        lexeme.range.clone(),
                        "inner doc comments are forbidden in .oxi source",
                    );
                }
                LexemeKind::HtmlMarker => {
                    self.report(
                        lexeme.range.clone(),
                        "HTML comments are forbidden in .oxi source",
                    );
                }
                _ => {}
            }
        }
        if source.lines().nth(180).is_some()
            && let Some((offset, _)) = source.match_indices('\n').nth(179)
        {
            self.report(
                offset + 1..offset + 1,
                ".oxi source may have at most 180 lines",
            );
        }
    }

    fn signature(&mut self, sig: &Signature, is_view: bool) {
        let name = sig.name.unraw().to_string();
        let range = sig.name.span().byte_range();
        let exported = match &sig.visibility {
            Visibility::Public(_) => true,
            Visibility::Restricted(vis) => vis.in_token.is_none() && vis.path.is_ident("crate"),
            Visibility::Inherited => false,
        };
        if exported
            && !sig.attrs.iter().any(|attr| {
                attr.path().is_ident("doc") && matches!(attr.meta, syn::Meta::NameValue(_))
            })
        {
            self.report(
                range.clone(),
                "exported views and styles require outer Rustdoc",
            );
        }
        let forbidden_view_prefix = ["render_", "build_", "make_", "create_", "draw_"]
            .iter()
            .any(|prefix| name.starts_with(prefix));
        if is_view && (!snake_case(&name) || forbidden_view_prefix) {
            self.report(
                range.clone(),
                "view names must be lowercase snake_case without a verb prefix",
            );
        }
        if !is_view && (!snake_case(&name) || name == "style" || name.ends_with("_style")) {
            self.report(
                range,
                "style names must be lowercase snake_case without a style suffix",
            );
        }
        if sig.args.len() > 3 {
            self.report(
                sig.parens.span.join().byte_range(),
                "views and styles may have at most 3 parameters",
            );
        }
        let mut bools = sig.args.iter().filter_map(|arg| match arg {
            FnArg::Typed(arg) if matches!(&*arg.ty, Type::Path(ty) if ty.qself.is_none() && ty.path.is_ident("bool")) => {
                Some(arg.ty.span().byte_range())
            }
            _ => None,
        });
        if let Some(second) = bools.nth(1) {
            self.report(
                second,
                "views and styles may have at most one bare bool parameter",
            );
        }
    }

    fn view(&mut self, body: &ViewBody) {
        if let Some(local) = body
            .setup
            .iter()
            .filter_map(|stmt| {
                if let Stmt::Local(local) = stmt {
                    Some(local)
                } else {
                    None
                }
            })
            .nth(12)
        {
            self.report(
                local.let_token.span.byte_range(),
                "view setup may have at most 12 let statements",
            );
        }
        self.node(&body.view.root, 1);
    }

    fn node(&mut self, node: &Node, depth: usize) {
        let Node::Element {
            tag,
            attributes,
            children,
            ..
        } = node
        else {
            return;
        };
        if let Some(segment) = tag.segments.last() {
            let name = segment.ident.unraw().to_string();
            let range = segment.ident.span().byte_range();
            if builtin(tag) && segment.ident == "node" {
                self.report(range, "write the built-in tag as <Node>");
            } else if !builtin(tag) && !snake_case(&name) {
                self.report(
                    range,
                    "component tags must end in a lowercase snake_case name",
                );
            }
        }
        if depth > 6 {
            self.report(
                tag.span().byte_range(),
                "visual tag nesting may have at most 6 levels",
            );
        }
        for attr in attributes {
            if builtin(tag) {
                roles::check_attribute(attr, self.roles, &mut |_, _, error| {
                    self.report(error.span().byte_range(), &error.to_string());
                });
            }
            let range = attr.braces.join().byte_range();
            if attr.statement_block
                && matches!(&attr.value, Expr::Block(block) if !block.block.stmts.is_empty())
            {
                self.report(
                    range,
                    "attribute values must be a single expression without setup statements",
                );
            } else if self
                .text
                .slice(range.clone())
                .matches('\n')
                .nth(2)
                .is_some()
            {
                self.report(range, "attribute values may span at most 3 lines");
            }
        }
        for child in children {
            self.node(child, depth + 1);
        }
    }

    fn report(&mut self, range: std::ops::Range<usize>, message: &str) {
        self.problems.push(self.text.problem(range, message));
    }
}

fn snake_case(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes.next().is_some_and(|byte| byte.is_ascii_lowercase())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

#[cfg(test)]
#[path = "lint_tests.rs"]
mod tests;
