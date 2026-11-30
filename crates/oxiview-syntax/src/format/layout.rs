//! Reflows trivia and moves Rust snippets while preserving quoted literal bytes.

use crate::source::{LexemeKind, Text};
use std::ops::Range;

pub(super) const INDENT: usize = 4;
pub(super) const WIDTH: usize = 100;

#[derive(Default)]
pub(super) struct Decoration {
    pub(super) leading: Vec<Range<usize>>,
    pub(super) suffix: Vec<Range<usize>>,
}

impl Decoration {
    pub(super) fn wrap(&self, text: &Text<'_>, indent: usize, mut content: String) -> String {
        for comment in &self.suffix {
            let line = content.rsplit('\n').next().unwrap_or_default();
            let base = if content.contains('\n') {
                leading_columns(line)
            } else {
                indent
            };
            content.push(' ');
            content.push_str(&snippet(text, comment.clone(), base));
        }
        if self.leading.is_empty() {
            content
        } else {
            let leading = comments(text, &self.leading, indent);
            join([leading, content], indent)
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.leading.is_empty() && self.suffix.is_empty()
    }
}

pub(super) fn attach(
    text: &Text<'_>,
    bounds: Range<usize>,
    extents: &[Range<usize>],
) -> (Vec<Decoration>, Vec<Range<usize>>) {
    let mut entries: Vec<Decoration> = Vec::with_capacity(extents.len());
    let mut cursor = bounds.start;
    for extent in extents {
        let mut decoration = Decoration::default();
        let mut same_line = true;
        for comment in text.comments(cursor..extent.start) {
            same_line &= !text.slice(cursor..comment.range.start).contains('\n');
            if let Some(previous) = entries.last_mut().filter(|_| same_line) {
                previous.suffix.push(comment.range.clone());
            } else {
                decoration.leading.push(comment.range.clone());
            }
            cursor = comment.range.end;
        }
        entries.push(decoration);
        cursor = extent.end;
    }
    let mut trailing = Vec::new();
    let mut same_line = true;
    for comment in text.comments(cursor..bounds.end) {
        same_line &= !text.slice(cursor..comment.range.start).contains('\n');
        if let Some(previous) = entries.last_mut().filter(|_| same_line) {
            previous.suffix.push(comment.range.clone());
        } else {
            trailing.push(comment.range.clone());
        }
        cursor = comment.range.end;
    }
    (entries, trailing)
}

pub(super) fn comment_ranges(text: &Text<'_>, range: Range<usize>) -> Vec<Range<usize>> {
    text.comments(range)
        .map(|comment| comment.range.clone())
        .collect()
}

pub(super) fn comments(text: &Text<'_>, ranges: &[Range<usize>], indent: usize) -> String {
    join(
        ranges.iter().map(|r| snippet(text, r.clone(), indent)),
        indent,
    )
}

pub(super) fn join(lines: impl IntoIterator<Item = String>, indent: usize) -> String {
    let mut output = String::new();
    for line in lines.into_iter().filter(|line| !line.is_empty()) {
        if !output.is_empty() {
            newline(&mut output, indent);
        }
        output.push_str(&line);
    }
    output
}

pub(super) fn newline(output: &mut String, indent: usize) {
    output.push('\n');
    output.extend(std::iter::repeat_n(' ', indent));
}

pub(super) fn fits(text: &str, indent: usize, width: usize) -> bool {
    !text.contains('\n') && indent + text.chars().count() <= width
}

pub(super) fn snippet(text: &Text<'_>, range: Range<usize>, indent: usize) -> String {
    let original = text.slice(range.clone());
    let line_start = text
        .slice(0..range.start)
        .rfind('\n')
        .map_or(0, |at| at + 1);
    let base = leading_columns(text.slice(line_start..range.start));
    let literals: Vec<_> = text
        .lexemes(range.clone())
        .filter(|lexeme| lexeme.kind == LexemeKind::Literal)
        .map(|lexeme| &lexeme.range)
        .collect();
    let mut lines = Vec::new();
    let mut start = range.start;
    let mut index = 0;
    for line in original.split_inclusive('\n') {
        let end = start + line.len();
        let body_end = end - usize::from(line.ends_with('\n'));
        let first = index;
        while literals.get(index).is_some_and(|lit| lit.end <= end) {
            index += 1;
        }
        let last = index + usize::from(literals.get(index).is_some_and(|lit| lit.start < end));
        let protected = literals.get(first..last).unwrap_or_default();
        let literal_start = protected.first().is_some_and(|lit| lit.start < start);
        let literal_end = protected.last().is_some_and(|lit| lit.end > body_end);
        let body = normalize_line(text, start..body_end, protected, literal_end);
        lines.push((body, literal_start, line.ends_with('\n')));
        start = end;
    }
    // A continuation can dedent from an inline opening token. Keep that
    // relative structure inside the new indentation boundary on both passes.
    let base = lines
        .iter()
        .skip(1)
        .filter(|(body, literal, ..)| !literal && !body.is_empty())
        .map(|(body, ..)| leading_columns(body))
        .fold(base, usize::min);
    let mut output = String::new();
    let mut blank = false;
    for (index, (body, inside_literal, has_newline)) in lines.into_iter().enumerate() {
        if !inside_literal && body.trim().is_empty() {
            if blank {
                continue;
            }
            blank = true;
        } else {
            blank = false;
        }
        if inside_literal {
            output.push_str(&body);
        } else {
            let trimmed = body.trim_start_matches(is_horizontal);
            if index > 0 && !trimmed.is_empty() {
                let relative = leading_columns(&body).saturating_sub(base);
                output.extend(std::iter::repeat_n(' ', indent + relative));
            }
            output.push_str(trimmed);
        }
        if has_newline {
            output.push('\n');
        }
    }
    output
}

fn normalize_line(
    text: &Text<'_>,
    range: Range<usize>,
    literals: &[&Range<usize>],
    literal_end: bool,
) -> String {
    let mut output = String::new();
    let mut cursor = range.start;
    for literal in literals {
        let start = literal.start.max(cursor).min(range.end);
        let end = literal.end.min(range.end);
        push_space_normalized(&mut output, text.slice(cursor..start));
        output.push_str(text.slice(start..end));
        cursor = end;
    }
    let tail = text.slice(cursor..range.end);
    let tail = if literal_end {
        tail
    } else {
        tail.trim_end_matches(is_horizontal)
    };
    push_space_normalized(&mut output, tail);
    output
}

fn push_space_normalized(output: &mut String, text: &str) {
    for (index, part) in text.split('\t').enumerate() {
        if index != 0 {
            output.extend(std::iter::repeat_n(' ', INDENT));
        }
        output.push_str(part);
    }
}

fn leading_columns(text: &str) -> usize {
    text.chars()
        .take_while(|ch| is_horizontal(*ch))
        .map(|ch| if ch == '\t' { INDENT } else { 1 })
        .sum()
}

fn is_horizontal(ch: char) -> bool {
    matches!(ch, ' ' | '\t' | '\r')
}
