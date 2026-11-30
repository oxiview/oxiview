//! Recovers Rust comments and quoted byte ranges even when tokenization fails.

use std::ops::Range;

pub(crate) struct Lexeme {
    pub(crate) kind: LexemeKind,
    pub(crate) range: Range<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LexemeKind {
    LineComment,
    BlockComment,
    OuterDoc,
    InnerDoc,
    UnclosedBlock,
    HtmlMarker,
    Literal,
}

impl LexemeKind {
    pub(crate) fn is_comment(self) -> bool {
        matches!(
            self,
            Self::LineComment
                | Self::BlockComment
                | Self::OuterDoc
                | Self::InnerDoc
                | Self::UnclosedBlock
        )
    }
}

pub(super) fn scan(text: &str) -> Vec<Lexeme> {
    let mut result = Vec::new();
    let mut at = 0;
    while let Some(tail) = text.get(at..).filter(|tail| !tail.is_empty()) {
        let (length, kind) = if tail.starts_with("//") {
            let kind = if tail.starts_with("//!") {
                LexemeKind::InnerDoc
            } else if tail.starts_with("///") && !tail.starts_with("////") {
                LexemeKind::OuterDoc
            } else {
                LexemeKind::LineComment
            };
            let length = tail.find('\n').map_or(tail.len(), |newline| {
                newline - usize::from(tail.as_bytes().get(newline.wrapping_sub(1)) == Some(&b'\r'))
            });
            (length, Some(kind))
        } else if tail.starts_with("/*") {
            let kind = if tail.starts_with("/*!") {
                LexemeKind::InnerDoc
            } else if tail.starts_with("/**")
                && !tail.starts_with("/***")
                && !tail.starts_with("/**/")
            {
                LexemeKind::OuterDoc
            } else {
                LexemeKind::BlockComment
            };
            match block_end(tail) {
                Some(end) => (end, Some(kind)),
                None => (tail.len(), Some(LexemeKind::UnclosedBlock)),
            }
        } else if tail.starts_with("<!--") {
            (4, Some(LexemeKind::HtmlMarker))
        } else if let Some(length) = literal_end(tail) {
            (length, Some(LexemeKind::Literal))
        } else {
            (skip_token_start(tail), None)
        };
        let end = at + length;
        if let Some(kind) = kind {
            result.push(Lexeme {
                kind,
                range: at..end,
            });
        }
        at = end;
    }
    result
}

fn skip_token_start(text: &str) -> usize {
    let word = text.trim_start_matches(|ch: char| {
        ch == '_'
            || ch.is_ascii_alphanumeric()
            || (!ch.is_ascii()
                && !ch.is_whitespace()
                && !matches!(ch, '\u{200e}' | '\u{200f}' | '\u{feff}'))
    });
    if word.len() < text.len() {
        text.len() - word.len()
    } else {
        text.chars().next().map_or(0, char::len_utf8)
    }
}

fn block_end(text: &str) -> Option<usize> {
    let mut depth = 1;
    let mut at = 2;
    while let Some(tail) = text.as_bytes().get(at..) {
        if tail.starts_with(b"*/") {
            depth -= 1;
            if depth == 0 {
                return Some(at + 2);
            }
            at += 2;
        } else if tail.starts_with(b"/*") {
            depth += 1;
            at += 2;
        } else if tail.is_empty() {
            break;
        } else {
            at += 1;
        }
    }
    None
}

fn literal_end(text: &str) -> Option<usize> {
    let body = text.strip_prefix(['b', 'c']).unwrap_or(text);
    let prefix = text.len() - body.len();
    if let Some(raw) = body.strip_prefix('r') {
        let hashes = raw.len() - raw.trim_start_matches('#').len();
        if let Some(contents) = raw.get(hashes..)?.strip_prefix('"') {
            let after_open = prefix + 2 + hashes;
            let closing = contents.match_indices('"').find(|(at, _)| {
                contents
                    .as_bytes()
                    .get(at + 1..at + 1 + hashes)
                    .is_some_and(|suffix| suffix.iter().all(|byte| *byte == b'#'))
            });
            return Some(closing.map_or(text.len(), |(at, _)| after_open + at + 1 + hashes));
        }
    }
    if let Some(contents) = body.strip_prefix('"') {
        let mut escaped = false;
        for (at, byte) in contents.bytes().enumerate() {
            if byte == b'"' && !escaped {
                return Some(prefix + at + 2);
            }
            escaped = byte == b'\\' && !escaped;
        }
        return Some(text.len());
    }
    // A lifetime starts with an apostrophe too. A character literal has just
    // one Unicode scalar or escape followed immediately by its closing quote.
    let contents = body.strip_prefix('\'')?;
    let after_char = if let Some(escape) = contents.strip_prefix('\\') {
        if let Some(unicode) = escape.strip_prefix("u{") {
            4 + unicode.find('}')?
        } else if escape.starts_with('x') {
            4
        } else {
            1 + escape.chars().next()?.len_utf8()
        }
    } else {
        contents.chars().next()?.len_utf8()
    };
    contents
        .get(after_char..)?
        .starts_with('\'')
        .then_some(prefix + after_char + 2)
}
