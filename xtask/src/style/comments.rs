//! Scans comments and suppressions without treating Rust literals as source trivia.

use std::{collections::HashSet, path::Path};

use super::Finding;

pub(super) fn check(path: &Path, source: &str, findings: &mut Vec<Finding>) -> HashSet<usize> {
    let mut excuses = HashSet::new();
    // Most files need no lexical work.
    if !["TODO", "FIXME", "style: allow-test-sleep"]
        .iter()
        .any(|word| source.contains(word))
    {
        return excuses;
    }
    let mut cursor = 0;
    let mut line = 1;
    let bytes = source.as_bytes();
    while cursor < bytes.len() {
        let rest = &bytes[cursor..];
        let comment = comment_end(rest);
        let length = comment.or_else(|| literal_end(rest)).unwrap_or(1);
        if comment.is_some() {
            let text = &source[cursor..cursor + length];
            check_comment(path, text, line, findings);
            if let Some(reason) = text
                .strip_prefix("//")
                .map(str::trim)
                .and_then(|text| text.strip_prefix("style: allow-test-sleep ("))
                .and_then(|text| text.strip_suffix(')'))
                && !reason.trim().is_empty()
            {
                excuses.insert(line);
            }
        }
        line += rest[..length].iter().filter(|&&byte| byte == b'\n').count();
        cursor += length;
    }
    excuses
}

fn check_comment(path: &Path, comment: &str, mut line: usize, findings: &mut Vec<Finding>) {
    for row in comment.lines() {
        for (offset, word) in ["TODO", "FIXME"]
            .into_iter()
            .flat_map(|word| row.match_indices(word))
        {
            let before = row[..offset].chars().next_back();
            let after = &row[offset + word.len()..];
            let word_char = |ch: char| ch.is_alphanumeric() || ch == '_';
            if !before.is_some_and(word_char)
                && !after.chars().next().is_some_and(word_char)
                && !after.starts_with("(M")
            {
                findings.push(Finding::new(
                    path,
                    line,
                    "todo-milestone",
                    format!("{word} requires a milestone such as {word}(M10)"),
                ));
            }
        }
        line += 1;
    }
}

pub(super) fn comment_end(bytes: &[u8]) -> Option<usize> {
    if bytes.starts_with(b"//") {
        return Some(
            bytes
                .iter()
                .position(|&byte| byte == b'\n')
                .unwrap_or(bytes.len()),
        );
    }
    if !bytes.starts_with(b"/*") {
        return None;
    }
    let (mut depth, mut end) = (1, 2);
    while end < bytes.len() && depth > 0 {
        match &bytes[end..] {
            [b'/', b'*', ..] => {
                depth += 1;
                end += 2;
            }
            [b'*', b'/', ..] => {
                depth -= 1;
                end += 2;
            }
            _ => end += 1,
        }
    }
    Some(end)
}

fn literal_end(bytes: &[u8]) -> Option<usize> {
    if bytes.starts_with(b"\"") {
        return Some(quoted_end(bytes));
    }
    // An apostrophe only starts a char when there is a closing quote after one
    // scalar or an escape. Lifetimes and labels can otherwise run into comments.
    if let [b'\'', first, ..] = bytes {
        let end = if *first == b'\\' {
            quoted_end(bytes)
        } else {
            let continuation = bytes[2..]
                .iter()
                .take_while(|byte| **byte & 0xc0 == 0x80)
                .count();
            3 + continuation
        };
        return (bytes.get(end - 1) == Some(&b'\'')).then_some(end);
    }
    if let Some(rest) = bytes.strip_prefix(b"r") {
        let hashes = rest.iter().take_while(|&&byte| byte == b'#').count();
        if rest.get(hashes) == Some(&b'"') {
            return Some(raw_end(bytes, hashes));
        }
    }
    None
}

fn quoted_end(bytes: &[u8]) -> usize {
    let mut index = 1;
    while let Some(&byte) = bytes.get(index) {
        index += 1;
        if byte == b'\\' {
            index += 1;
        } else if byte == bytes[0] {
            return index;
        }
    }
    bytes.len()
}

fn raw_end(bytes: &[u8], hashes: usize) -> usize {
    for (index, &byte) in bytes.iter().enumerate().skip(hashes + 2) {
        let end = index + 1 + hashes;
        if byte == b'"'
            && bytes
                .get(index + 1..end)
                .is_some_and(|tail| tail.iter().all(|&b| b == b'#'))
        {
            return end;
        }
    }
    bytes.len()
}
