//! Lightweight Rust and `.oxi` lexical syntax highlighter producing [`RichText`] spans.

use crate::ui::{LayoutExt, TypeRole, font, px};
use oxiview::input::{NodeSemantics, SemanticRole};
use oxiview::style::{Edges, LayoutPatch, Overflow, StylePatch};
use oxiview::text::{RichText, TextSpan, TextSpanStyle};
use oxiview::{Color, View, rich_text};

#[derive(Clone, Copy)]
struct SyntaxPalette {
    keyword: Color,
    tag: Color,
    ty: Color,
    call: Color,
    attr: Color,
    string: Color,
    number: Color,
    comment: Color,
    punct: Color,
}

impl SyntaxPalette {
    fn for_dark(dark: bool) -> Self {
        if dark {
            Self {
                keyword: Color::from_rgba8(192, 132, 252, 255),
                tag: Color::from_rgba8(94, 234, 212, 255),
                ty: Color::from_rgba8(125, 211, 252, 255),
                call: Color::from_rgba8(165, 180, 252, 255),
                attr: Color::from_rgba8(147, 197, 253, 255),
                string: Color::from_rgba8(134, 239, 172, 255),
                number: Color::from_rgba8(252, 211, 77, 255),
                comment: Color::from_rgba8(110, 118, 138, 255),
                punct: Color::from_rgba8(139, 147, 167, 255),
            }
        } else {
            Self {
                keyword: Color::from_rgba8(124, 58, 237, 255),
                tag: Color::from_rgba8(15, 118, 110, 255),
                ty: Color::from_rgba8(3, 105, 161, 255),
                call: Color::from_rgba8(67, 56, 202, 255),
                attr: Color::from_rgba8(29, 78, 216, 255),
                string: Color::from_rgba8(21, 128, 61, 255),
                number: Color::from_rgba8(180, 83, 9, 255),
                comment: Color::from_rgba8(107, 114, 128, 255),
                punct: Color::from_rgba8(100, 116, 139, 255),
            }
        }
    }
}

pub(crate) fn example(
    s: &crate::app::Studio,
    l: crate::i18n::Locale,
    language: &str,
    source: &'static str,
) -> View {
    use crate::ui::{badge, button, changing, panel, wall};
    let studio = s.clone();
    let theme = s.appearance;
    panel()
        .child(wall(8.).child(badge(language)).child(button(
            l.tr("Copy Code", "复制代码"),
            move || {
                studio.copy(source, l.tr("Code copied", "代码已复制"));
            },
        )))
        .child(changing(
            move || theme.get(),
            move |mode| Ok(code_block(source, "Code", mode == 1)),
        ))
}

/// Renders a selectable, container-bounded syntax-highlighted Rust or `.oxi` code block.
pub(crate) fn code_block(source: &str, accessible_label: &str, dark: bool) -> View {
    let base = font(TypeRole::CodeMd);
    let rich = highlight(source, dark);
    rich_text(rich, base)
        .semantics(NodeSemantics::new(SemanticRole::Label, accessible_label))
        .selectable(true)
        .pad(12., 14.)
        .theme_type("code")
        .style_patch(StylePatch {
            overflow: Some(Overflow::Clip),
            layout: LayoutPatch {
                min_width: Some(px(0.)),
                border_width: Some(Edges::all(1.)),
                ..Default::default()
            },
            ..Default::default()
        })
}

/// Tokenizes Rust and `.oxi` source into non-overlapping UTF-8 [`RichText`] spans.
pub(crate) fn highlight(source: &str, dark: bool) -> RichText {
    let palette = SyntaxPalette::for_dark(dark);
    let bytes = source.as_bytes();
    let mut spans = Vec::new();
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index].is_ascii_whitespace() {
            index += 1;
        } else if let Some(next) = scan_comment_or_tag(bytes, index, palette, &mut spans) {
            index = next;
        } else if bytes[index] == b'"' {
            index = scan_string(bytes, index, palette.string, &mut spans);
        } else if bytes[index].is_ascii_digit() {
            index = scan_number(bytes, index, palette.number, &mut spans);
        } else if is_ident_start(bytes[index]) {
            index = scan_ident(source, bytes, index, palette, &mut spans);
        } else {
            index = scan_punct(source, bytes, index, palette.punct, &mut spans);
        }
    }

    RichText::new(source, spans).unwrap_or_else(|_| RichText::plain(source))
}

fn scan_comment_or_tag(
    bytes: &[u8],
    start: usize,
    p: SyntaxPalette,
    spans: &mut Vec<TextSpan>,
) -> Option<usize> {
    let b = bytes[start];
    if b == b'/' && bytes.get(start + 1) == Some(&b'/') {
        let mut end = start + 2;
        while end < bytes.len() && bytes[end] != b'\n' {
            end += 1;
        }
        push(spans, start, end, p.comment, None, true);
        return Some(end);
    }
    if b == b'/' && bytes.get(start + 1) == Some(&b'>') {
        push(spans, start, start + 2, p.tag, Some(600), false);
        return Some(start + 2);
    }
    if b == b'<' {
        if bytes.get(start + 1) == Some(&b'/')
            && bytes.get(start + 2).is_some_and(u8::is_ascii_alphabetic)
        {
            let mut end = take_ident(bytes, start + 2);
            if bytes.get(end) == Some(&b'>') {
                end += 1;
            }
            push(spans, start, end, p.tag, Some(600), false);
            return Some(end);
        }
        if bytes.get(start + 1).is_some_and(u8::is_ascii_alphabetic) {
            let end = take_ident(bytes, start + 1);
            push(spans, start, end, p.tag, Some(600), false);
            return Some(end);
        }
    }
    None
}

fn scan_string(bytes: &[u8], start: usize, color: Color, spans: &mut Vec<TextSpan>) -> usize {
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i = (i + 2).min(bytes.len());
        } else if bytes[i] == b'"' {
            i += 1;
            break;
        } else {
            i += 1;
        }
    }
    push(spans, start, i, color, None, false);
    i
}

fn scan_number(bytes: &[u8], start: usize, color: Color, spans: &mut Vec<TextSpan>) -> usize {
    let mut i = start + 1;
    while i < bytes.len()
        && (bytes[i].is_ascii_digit()
            || bytes[i] == b'_'
            || (bytes[i] == b'.'
                && bytes.get(i + 1) != Some(&b'.')
                && bytes.get(i + 1).is_none_or(|next| !is_ident_start(*next))))
    {
        i += 1;
    }
    push(spans, start, i, color, None, false);
    i
}

fn scan_ident(
    source: &str,
    bytes: &[u8],
    start: usize,
    p: SyntaxPalette,
    spans: &mut Vec<TextSpan>,
) -> usize {
    let after_dot =
        start > 0 && bytes[start - 1] == b'.' && (start < 2 || bytes[start - 2] != b'.');
    let mut end = take_ident(bytes, start);
    let is_macro = bytes.get(end) == Some(&b'!');
    let word = &source[start..end];
    if is_macro {
        end += 1;
    }
    let next_non_ws = bytes[end..]
        .iter()
        .copied()
        .find(|c| !c.is_ascii_whitespace());
    if is_keyword(word) || is_macro {
        push(spans, start, end, p.keyword, Some(600), false);
    } else if bytes[start].is_ascii_uppercase() {
        push(spans, start, end, p.ty, Some(500), false);
    } else if next_non_ws == Some(b'(') {
        push(spans, start, end, p.call, None, false);
    } else if is_attr_or_field(bytes, end, after_dot) {
        push(spans, start, end, p.attr, None, false);
    }
    end
}

fn scan_punct(
    source: &str,
    bytes: &[u8],
    start: usize,
    color: Color,
    spans: &mut Vec<TextSpan>,
) -> usize {
    if !bytes[start].is_ascii() {
        return start + source[start..].chars().next().map_or(1, char::len_utf8);
    }
    let mut end = start + 1;
    while end < bytes.len() && is_plain_punct(bytes, end) {
        end += 1;
    }
    push(spans, start, end, color, None, false);
    end
}

fn is_plain_punct(bytes: &[u8], i: usize) -> bool {
    let b = bytes[i];
    b.is_ascii()
        && !b.is_ascii_whitespace()
        && !is_ident_start(b)
        && !b.is_ascii_digit()
        && b != b'"'
        && b != b'<'
        && !(b == b'/' && matches!(bytes.get(i + 1), Some(b'/' | b'>')))
}

fn take_ident(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && is_ident_continue(bytes[i]) {
        i += 1;
    }
    i
}

fn push(
    spans: &mut Vec<TextSpan>,
    start: usize,
    end: usize,
    color: Color,
    weight: Option<u16>,
    italic: bool,
) {
    if start < end {
        spans.push(TextSpan {
            range: start..end,
            style: TextSpanStyle {
                color: Some(color),
                weight,
                italic,
                ..Default::default()
            },
        });
    }
}

const fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

const fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_keyword(word: &str) -> bool {
    matches!(
        word,
        "let"
            | "mut"
            | "pub"
            | "crate"
            | "fn"
            | "view"
            | "style"
            | "use"
            | "impl"
            | "struct"
            | "enum"
            | "if"
            | "else"
            | "match"
            | "for"
            | "in"
            | "return"
            | "true"
            | "false"
            | "const"
            | "static"
            | "where"
            | "move"
    )
}

fn is_attr_or_field(bytes: &[u8], mut idx: usize, after_dot: bool) -> bool {
    while idx < bytes.len() && bytes[idx] == b' ' {
        idx += 1;
    }
    if bytes.get(idx) == Some(&b'=') && bytes.get(idx + 1) != Some(&b'=') {
        return bytes.get(idx + 1) == Some(&b'{');
    }
    if bytes.get(idx) == Some(&b':') && bytes.get(idx + 1) != Some(&b':') {
        return true;
    }
    after_dot
}
