//! Orders module sections, renders signatures, and formats outer Style fields.

use super::{
    Formatter, INDENT,
    imports::Imports,
    layout::{Decoration, WIDTH, attach, comment_ranges, comments, fits, join, newline, snippet},
    tree::path_name,
};
use crate::{
    oxi::{
        CrateDirective,
        grammar::{Body, ModuleItem, NamedItem, Signature},
    },
    source::{Module, Text, extent},
};
use std::ops::Range;
use syn::{Expr, ExprStruct, FnArg, Item, Visibility, spanned::Spanned};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Section {
    Directive,
    Imports,
    Rust,
    ExportedViews,
    PrivateViews,
    ExportedStyles,
    PrivateStyles,
}

pub(super) struct Part {
    section: Section,
    body: String,
    trivia: Decoration,
}

impl Part {
    pub(super) fn new(section: Section, body: String, trivia: Decoration) -> Self {
        Self {
            section,
            body,
            trivia,
        }
    }

    fn starts_header(&self) -> bool {
        matches!(self.section, Section::Directive | Section::Imports) || starts_doc(&self.body)
    }
}

impl Formatter<'_> {
    pub(super) fn module(&self, module: Module, start: usize) -> String {
        let directive_range = module.directive.as_ref().map(CrateDirective::extent);
        let ranges: Vec<_> = directive_range
            .iter()
            .cloned()
            .chain(module.items.iter().map(item_extent))
            .collect();
        let (mut trivia, trailing) = attach(self.text, start..self.text.source.len(), &ranges);
        let mut header = Vec::new();
        if let Some((entry, range)) = trivia.first_mut().zip(ranges.first()) {
            if let Some(split) = header_break(self.text, &entry.leading, range.start) {
                header.extend(entry.leading.drain(..=split));
            } else if directive_range.is_some()
                || matches!(module.items.first(), Some(ModuleItem::Rust(item)) if matches!(**item, Item::Use(_)))
                || starts_doc(self.text.slice(range.clone()))
            {
                header.append(&mut entry.leading);
            }
        }
        let mut trivia = trivia.into_iter();
        let mut parts = Vec::new();
        if let Some(directive) = module.directive {
            parts.push(Part::new(
                Section::Directive,
                self.directive(&directive, 0),
                trivia.next().unwrap_or_default(),
            ));
        }

        let mut imports = Imports::default();
        for (item, trivia) in module.items.iter().zip(trivia) {
            let range = item_extent(item);
            match item {
                ModuleItem::Rust(item) => {
                    if let Item::Use(item) = &**item {
                        imports.add(self.text, item, range, trivia);
                    } else {
                        parts.push(Part::new(
                            Section::Rust,
                            snippet(self.text, range, 0),
                            trivia,
                        ));
                    }
                }
                ModuleItem::Named(item) => {
                    let exported = !matches!(item.signature.visibility, Visibility::Inherited);
                    let section = match (&item.body, exported) {
                        (Body::View(_), true) => Section::ExportedViews,
                        (Body::View(_), false) => Section::PrivateViews,
                        (Body::Style(_), true) => Section::ExportedStyles,
                        (Body::Style(_), false) => Section::PrivateStyles,
                    };
                    parts.push(Part::new(section, self.named(item), trivia));
                }
            }
        }
        parts.extend(imports.into_parts());
        parts.sort_by_key(|part| part.section);
        if header.is_empty()
            && let Some(first) = parts.first_mut().filter(|part| part.starts_header())
        {
            header.append(&mut first.trivia.leading);
        }

        let mut output = comments(self.text, &header, 0);
        let mut previous = None;
        for part in parts {
            if !output.is_empty() {
                output.push('\n');
                if previous != Some(Section::Imports) || part.section != Section::Imports {
                    output.push('\n');
                }
            }
            output.push_str(&part.trivia.wrap(self.text, 0, part.body));
            previous = Some(part.section);
        }
        if !trailing.is_empty() {
            if !output.is_empty() {
                output.push_str("\n\n");
            }
            output.push_str(&comments(self.text, &trailing, 0));
        }
        output
    }

    fn named(&self, item: &NamedItem) -> String {
        let bounds =
            item.braces.span.open().byte_range().end..item.braces.span.close().byte_range().start;
        let body = match &item.body {
            Body::View(body) => self.view(&body.view, &body.setup, bounds, INDENT),
            Body::Style(style) => self.style(style, bounds),
        };
        let mut output = self.signature(item);
        if !body.is_empty() {
            newline(&mut output, INDENT);
            output.push_str(&body);
            newline(&mut output, 0);
        }
        output.push('}');
        output
    }

    fn signature(&self, item: &NamedItem) -> String {
        let sig = &item.signature;
        let start = signature_start(sig);
        let brace = item.braces.span.open().byte_range();
        let header = start..brace.end;
        let args = sig.parens.span.join().byte_range();
        let prefix = header.start..args.start;
        let suffix = args.end..brace.start;
        // Comments crossing signature punctuation keep their original Rust token layout.
        let declaration = if self
            .text
            .comments(prefix)
            .chain(self.text.comments(suffix))
            .next()
            .is_some()
        {
            snippet(self.text, header, 0)
        } else {
            self.signature_without_comments_at_delimiters(sig)
        };
        let attr_ranges: Vec<_> = sig
            .attrs
            .iter()
            .map(|attr| attr.span().byte_range())
            .collect();
        let (trivia, trailing) = attach(
            self.text,
            item_extent_named(item).start..start,
            &attr_ranges,
        );
        join(
            attr_ranges
                .into_iter()
                .zip(trivia)
                .map(|(range, trivia)| trivia.wrap(self.text, 0, snippet(self.text, range, 0)))
                .chain([comments(self.text, &trailing, 0), declaration]),
            0,
        )
    }

    fn signature_without_comments_at_delimiters(&self, sig: &Signature) -> String {
        let vis = visibility(&sig.visibility);
        let generic = if sig.generics.params.is_empty() {
            String::new()
        } else {
            snippet(self.text, sig.generics.span().byte_range(), 0)
        };
        let vis_space = if vis.is_empty() { "" } else { " " };
        let mut header = format!("{vis}{vis_space}{} {}{generic}(", sig.keyword, sig.name);
        let where_clause = sig
            .where_clause
            .as_ref()
            .map(|clause| snippet(self.text, clause.span().byte_range(), 0))
            .unwrap_or_default();
        let where_space = if where_clause.is_empty() { "" } else { " " };
        let ranges: Vec<_> = sig
            .args
            .pairs()
            .map(|pair| {
                let arg = pair.value().span().byte_range();
                let end = pair
                    .punct()
                    .map_or(arg.end, |comma| comma.span.byte_range().end);
                arg.start..end
            })
            .collect();
        let (mut trivia, trailing) = attach(
            self.text,
            sig.parens.span.open().byte_range().end..sig.parens.span.close().byte_range().start,
            &ranges,
        );
        for ((arg, range), decoration) in sig.args.iter().zip(&ranges).zip(&mut trivia) {
            decoration.leading.extend(comment_ranges(
                self.text,
                arg.span().byte_range().end..range.end,
            ));
        }
        let params: Vec<_> = sig.args.iter().map(|arg| self.parameter(arg)).collect();
        let inline = format!(
            "{header}{}){where_space}{where_clause} {{",
            params.join(", ")
        );
        if trivia.iter().all(Decoration::is_empty)
            && trailing.is_empty()
            && (fits(&inline, 0, WIDTH) || (sig.args.is_empty() && where_clause.is_empty()))
        {
            return inline;
        }

        for (param, decoration) in params.into_iter().zip(trivia) {
            newline(&mut header, INDENT);
            header.push_str(&decoration.wrap(self.text, INDENT, format!("{param},")));
        }
        if !trailing.is_empty() {
            newline(&mut header, INDENT);
            header.push_str(&comments(self.text, &trailing, INDENT));
        }
        if !sig.args.is_empty() || !trailing.is_empty() {
            newline(&mut header, 0);
        }
        header.push(')');
        header.push_str(where_space);
        header.push_str(&where_clause);
        header.push_str(" {");
        header
    }

    fn parameter(&self, arg: &FnArg) -> String {
        let range = arg.span().byte_range();
        if let FnArg::Typed(arg) = arg
            && arg.attrs.is_empty()
            && self.text.comments(range.clone()).next().is_none()
        {
            let pat = snippet(self.text, arg.pat.span().byte_range(), INDENT);
            if pat.contains('\n') {
                return snippet(self.text, range, INDENT);
            }
            let ty = snippet(self.text, arg.ty.span().byte_range(), INDENT);
            format!("{pat}: {ty}")
        } else {
            snippet(self.text, range, INDENT)
        }
    }

    fn style(&self, style: &ExprStruct, bounds: Range<usize>) -> String {
        let mut ranges: Vec<_> = style
            .fields
            .pairs()
            .map(|pair| {
                let field = pair.value().span().byte_range();
                let end = pair
                    .punct()
                    .map_or(field.end, |comma| comma.span.byte_range().end);
                field.start..end
            })
            .collect();
        let spread = style
            .dot2_token
            .as_ref()
            .zip(style.rest.as_deref())
            .map(|(dots, rest)| (extent(dots.spans[0], rest.span()), rest));
        ranges.extend(spread.iter().map(|(range, _)| range.clone()));
        let (mut trivia, mut trailing) = attach(self.text, bounds, &ranges);
        let mut base = String::new();
        if let Some(((range, rest), decoration)) =
            spread.zip(trivia.pop_if(|_| style.rest.is_some()))
        {
            if redundant_default(rest) {
                let mut retained = decoration.leading;
                retained.extend(comment_ranges(self.text, range));
                retained.extend(decoration.suffix);
                retained.append(&mut trailing);
                trailing = retained;
            } else {
                let expr = rest.span().byte_range();
                let body = if self.text.comments(range.start..expr.start).next().is_none() {
                    format!("..{}", snippet(self.text, expr, INDENT))
                } else {
                    snippet(self.text, range, INDENT)
                };
                base = decoration.wrap(self.text, INDENT, body);
            }
        }
        let mut fields: Vec<_> = style
            .fields
            .iter()
            .zip(ranges)
            .zip(trivia)
            .map(|((field, range), mut trivia)| {
                let field_range = field.span().byte_range();
                trivia
                    .leading
                    .extend(comment_ranges(self.text, field_range.end..range.end));
                let name = match &field.member {
                    syn::Member::Named(name) => name.to_string(),
                    syn::Member::Unnamed(index) => index.index.to_string(),
                };
                let body = if field.attrs.is_empty()
                    && field.colon_token.is_some()
                    && self
                        .text
                        .comments(field_range.start..field.expr.span().byte_range().start)
                        .next()
                        .is_none()
                {
                    format!(
                        "{name}: {}",
                        snippet(self.text, field.expr.span().byte_range(), INDENT)
                    )
                } else {
                    snippet(self.text, field_range, INDENT)
                };
                (
                    style_rank(&name),
                    name,
                    trivia.wrap(self.text, INDENT, format!("{body},")),
                )
            })
            .collect();
        fields.sort_by(|left, right| (left.0, &left.1).cmp(&(right.0, &right.1)));
        join(
            fields
                .into_iter()
                .map(|(_, _, body)| body)
                .chain([base, comments(self.text, &trailing, INDENT)]),
            INDENT,
        )
    }
}

pub(super) fn visibility(vis: &Visibility) -> String {
    match vis {
        Visibility::Inherited => String::new(),
        Visibility::Public(_) => "pub".into(),
        Visibility::Restricted(vis) => {
            let prefix = if vis.in_token.is_some() { "in " } else { "" };
            format!("pub({prefix}{})", path_name(&vis.path))
        }
    }
}

fn signature_start(sig: &Signature) -> usize {
    if matches!(sig.visibility, Visibility::Inherited) {
        sig.keyword.span().byte_range().start
    } else {
        sig.visibility.span().byte_range().start
    }
}

fn item_extent(item: &ModuleItem) -> Range<usize> {
    match item {
        ModuleItem::Named(item) => item_extent_named(item),
        ModuleItem::Rust(item) => item.span().byte_range(),
    }
}

fn item_extent_named(item: &NamedItem) -> Range<usize> {
    let sig = &item.signature;
    let start = sig.attrs.first().map_or_else(
        || signature_start(sig),
        |attr| attr.span().byte_range().start,
    );
    start..item.braces.span.close().byte_range().end
}

fn starts_doc(source: &str) -> bool {
    (source.starts_with("///") && !source.starts_with("////"))
        || (source.starts_with("/**") && !source.starts_with("/***") && !source.starts_with("/**/"))
}

fn header_break(text: &Text<'_>, comments: &[Range<usize>], end: usize) -> Option<usize> {
    let starts = comments
        .iter()
        .skip(1)
        .map(|comment| comment.start)
        .chain([end]);
    comments
        .iter()
        .zip(starts)
        .position(|(comment, next)| text.slice(comment.end..next).matches('\n').nth(1).is_some())
}

fn style_rank(name: &str) -> usize {
    const FIELDS: &[&str] = &[
        "layout",
        "background",
        "border_color",
        "border_radii",
        "corner_radii",
        "transform",
        "opacity",
        "z_index",
        "overflow",
        "hit_test",
        "stationary_hover_updates",
        "cursor",
    ];
    FIELDS
        .iter()
        .position(|field| *field == name)
        .unwrap_or(FIELDS.len())
}

fn redundant_default(expr: &Expr) -> bool {
    let Expr::Call(call) = expr else {
        return false;
    };
    let Expr::Path(function) = &*call.func else {
        return false;
    };
    if !call.args.is_empty()
        || function.qself.is_some()
        || !function.attrs.is_empty()
        || !call.attrs.is_empty()
        || function
            .path
            .segments
            .iter()
            .any(|segment| !segment.arguments.is_empty())
    {
        return false;
    }
    let name = path_name(&function.path);
    matches!(
        name.as_str(),
        "Default::default"
            | "::core::default::Default::default"
            | "core::default::Default::default"
            | "::std::default::Default::default"
            | "std::default::Default::default"
    )
}
