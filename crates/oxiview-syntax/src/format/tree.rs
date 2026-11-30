//! Formats fragment roots, nested tags, and their embedded Rust.

use super::{
    Formatter, INDENT,
    layout::{WIDTH, attach, comment_ranges, comments, fits, join, newline, snippet},
};
use crate::{
    oxi::CrateDirective,
    view::{
        ViewInput,
        ast::{Attribute, Node, builtin},
    },
};
use proc_macro2::extra::DelimSpan;
use std::ops::Range;
use syn::{Path, Stmt, spanned::Spanned};

impl Formatter<'_> {
    pub(super) fn view(
        &self,
        view: &ViewInput,
        setup: &[Stmt],
        bounds: Range<usize>,
        indent: usize,
    ) -> String {
        let root = view.root.extent();
        let ranges: Vec<_> = setup
            .iter()
            .map(|stmt| stmt.span().byte_range())
            .chain(view.directive.as_ref().map(CrateDirective::extent))
            .chain([root])
            .collect();
        let (trivia, trailing) = attach(self.text, bounds, &ranges);
        let items = setup
            .iter()
            .map(|stmt| snippet(self.text, stmt.span().byte_range(), indent))
            .chain(
                view.directive
                    .as_ref()
                    .map(|directive| self.directive(directive, indent)),
            )
            .chain([self.node(&view.root, indent)]);
        join(
            items
                .zip(trivia)
                .map(|(item, trivia)| trivia.wrap(self.text, indent, item))
                .chain([comments(self.text, &trailing, indent)]),
            indent,
        )
    }

    pub(super) fn directive(&self, directive: &CrateDirective, indent: usize) -> String {
        let range = directive.extent();
        if self.text.comments(range.clone()).next().is_some() {
            snippet(self.text, range, indent)
        } else {
            format!("crate = {};", path_name(&directive.path))
        }
    }

    fn node(&self, node: &Node, indent: usize) -> String {
        let Node::Element {
            tag,
            attributes,
            children,
            opening_end,
            closing_start,
            ..
        } = node
        else {
            let Node::Expression(_, braces) = node else {
                return String::new();
            };
            return self.expression(*braces, indent);
        };
        let name = if builtin(tag) {
            "Node".into()
        } else {
            path_name(tag)
        };
        let start = format!("<{name}");
        let child_indent = indent + INDENT;
        let extent = node.extent();
        let opening_end = opening_end.byte_range().end;
        let end = closing_start.map_or(extent.end, |span| span.byte_range().start);
        let child_ranges: Vec<_> = children.iter().map(Node::extent).collect();
        let (trivia, mut trailing) = attach(self.text, opening_end..end, &child_ranges);
        if closing_start.is_some() {
            trailing.extend(comment_ranges(self.text, end..extent.end));
        }
        let self_closing = children.is_empty() && trailing.is_empty();
        let closing = if self_closing { "/>" } else { ">" };
        let tag_span = tag.span().byte_range();
        let before_attrs = comment_ranges(self.text, extent.start..tag_span.end);
        let attributes = self.attributes(
            attributes,
            tag_span.end..opening_end,
            builtin(tag),
            child_indent,
        );
        let before_attrs = comments(self.text, &before_attrs, child_indent);
        let mut opening = start;
        let inline = format!(
            "{opening}{}{closing}",
            if attributes.lines.is_empty() {
                String::new()
            } else {
                format!(" {}", attributes.lines.join(" "))
            },
        );
        let inline_opening =
            attributes.compact && before_attrs.is_empty() && fits(&inline, indent, WIDTH);
        if inline_opening {
            opening = inline;
        } else {
            for part in std::iter::once(before_attrs)
                .chain(attributes.lines)
                .filter(|line| !line.is_empty())
            {
                newline(&mut opening, child_indent);
                opening.push_str(&part);
            }
            newline(&mut opening, indent);
            opening.push_str(closing);
        }
        if self_closing {
            return opening;
        }

        let close_tag = format!("</{name}>");
        if inline_opening
            && trailing.is_empty()
            && let [Node::Expression(_, braces)] = children.as_slice()
            && trivia.first().is_some_and(|part| part.is_empty())
            && self
                .text
                .comments(braces.join().byte_range())
                .next()
                .is_none()
        {
            let child = self.expression(*braces, child_indent);
            let line = format!("{opening}{child}{close_tag}");
            if fits(&line, indent, 80) {
                return line;
            }
        }
        for (child, trivia) in children.iter().zip(trivia) {
            newline(&mut opening, child_indent);
            opening.push_str(&trivia.wrap(self.text, child_indent, self.node(child, child_indent)));
        }
        if !trailing.is_empty() {
            newline(&mut opening, child_indent);
            opening.push_str(&comments(self.text, &trailing, child_indent));
        }
        newline(&mut opening, indent);
        opening.push_str(&close_tag);
        opening
    }

    fn attributes(
        &self,
        attrs: &[Attribute],
        bounds: Range<usize>,
        builtin: bool,
        indent: usize,
    ) -> TagAttributes {
        let extents: Vec<_> = attrs
            .iter()
            .map(|attr| attr.name.span().byte_range().start..attr.braces.close().byte_range().end)
            .collect();
        let (trivia, trailing) = attach(self.text, bounds, &extents);
        let mut entries: Vec<_> = attrs
            .iter()
            .zip(trivia)
            .map(|(attr, mut trivia)| {
                let name = attr.name.to_string();
                trivia.leading.extend(comment_ranges(
                    self.text,
                    attr.name.span().byte_range().end..attr.braces.open().byte_range().start,
                ));
                let body = format!("{name}={}", self.expression(attr.braces, indent));
                let inline = trivia.is_empty();
                (
                    attribute_bucket(&name),
                    name,
                    trivia.wrap(self.text, indent, body),
                    inline,
                )
            })
            .collect();
        if builtin {
            entries.sort_by(|left, right| (left.0, &left.1).cmp(&(right.0, &right.1)));
        }
        let compact = entries.len() <= 2
            && trailing.is_empty()
            && entries.iter().all(|(_, _, _, inline)| *inline);
        let mut lines: Vec<_> = entries
            .into_iter()
            .map(|(_, _, layout, _)| layout)
            .collect();
        if !trailing.is_empty() {
            lines.push(comments(self.text, &trailing, indent));
        }
        TagAttributes { lines, compact }
    }

    fn expression(&self, braces: DelimSpan, indent: usize) -> String {
        let inner = braces.open().byte_range().end..braces.close().byte_range().start;
        let source = self.text.slice(inner.clone());
        let trimmed = source.trim_start();
        let start = inner.start + source.len() - trimmed.len();
        let end = start + trimmed.trim_end().len();
        let mut result = String::from("{");
        result.push_str(&snippet(self.text, start..end, indent));
        if self
            .text
            .comments(start..end)
            .last()
            .is_some_and(|comment| {
                comment.range.end >= end && self.text.slice(comment.range.clone()).starts_with("//")
            })
        {
            newline(&mut result, indent);
        }
        result.push('}');
        result
    }
}

struct TagAttributes {
    lines: Vec<String>,
    compact: bool,
}

pub(super) fn path_name(path: &Path) -> String {
    let mut output = String::new();
    for (index, segment) in path.segments.iter().enumerate() {
        if index > 0 || path.leading_colon.is_some() {
            output.push_str("::");
        }
        output.push_str(&segment.ident.to_string());
    }
    output
}

fn attribute_bucket(name: &str) -> u8 {
    match name {
        "id" | "key" | "theme_type" | "theme_variant" => 1,
        "focusable" | "keymap" | "overlay" | "semantics" | "tab_index" => 4,
        name if name.starts_with("bind_") => 3,
        name if name.starts_with("on_") => 5,
        _ => 2,
    }
}
