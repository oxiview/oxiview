//! Segments UTF-8 text and applies a field’s line-break policy before editing.

use super::{EditMode, Editor};
use icu_segmenter::{GraphemeClusterSegmenter, WordSegmenter, WordSegmenterBorrowed};
use std::{borrow::Cow, ops::Range, sync::OnceLock};

impl Editor {
    fn boundaries(&self) -> &[usize] {
        self.graphemes
            .get_or_init(|| grapheme_boundaries(&self.source).collect())
    }

    pub(super) fn previous_grapheme(&self, offset: usize) -> usize {
        let boundaries = self.boundaries();
        let index = boundaries.partition_point(|&boundary| boundary < offset);
        boundaries
            .get(index.saturating_sub(1))
            .copied()
            .unwrap_or(0)
    }

    pub(super) fn next_grapheme(&self, offset: usize) -> usize {
        let boundaries = self.boundaries();
        let index = boundaries.partition_point(|&boundary| boundary <= offset);
        boundaries.get(index).copied().unwrap_or(self.source.len())
    }

    pub(super) fn expand_to_graphemes(&self, range: Range<usize>) -> Range<usize> {
        if range.is_empty() {
            return range;
        }
        let boundaries = self.boundaries();
        let start = boundaries.partition_point(|&boundary| boundary <= range.start) - 1;
        let end = boundaries.partition_point(|&boundary| boundary < range.end);
        boundaries[start]..boundaries[end]
    }

    pub(super) fn previous_word(&self, offset: usize) -> usize {
        word_ranges(&self.source)
            .take_while(|word| word.start < offset)
            .last()
            .map_or(0, |word| word.start)
    }

    pub(super) fn next_word(&self, offset: usize) -> usize {
        word_ranges(&self.source)
            .find(|word| word.end > offset)
            .map_or(self.source.len(), |word| word.end)
    }
}

fn is_line_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

pub(super) fn has_line_break(text: &str) -> bool {
    text.contains(is_line_break)
}

pub(super) fn truncate_chars(text: &str, max_chars: usize) -> &str {
    text.char_indices()
        .nth(max_chars)
        .map_or(text, |(end, _)| &text[..end])
}

pub(super) fn normalize(mode: EditMode, text: &str) -> Cow<'_, str> {
    if mode != EditMode::SingleLine || !has_line_break(text) {
        return Cow::Borrowed(text);
    }
    let mut normalized = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' && chars.peek() == Some(&'\n') {
            chars.next();
        }
        normalized.push(if is_line_break(c) { ' ' } else { c });
    }
    Cow::Owned(normalized)
}

pub(super) fn normalize_mark(
    mode: EditMode,
    range: Range<usize>,
    text: &str,
) -> (Range<usize>, Cow<'_, str>) {
    let normalized = normalize(mode, text);
    let range = if matches!(&normalized, Cow::Owned(_)) {
        normalize(mode, &text[..range.start]).len()..normalize(mode, &text[..range.end]).len()
    } else {
        range
    };
    (range, normalized)
}

pub(crate) fn grapheme_boundaries(text: &str) -> impl Iterator<Item = usize> + '_ {
    GraphemeClusterSegmenter::new().segment_str(text)
}

pub(crate) fn word_segmenter() -> &'static WordSegmenterBorrowed<'static> {
    static WORDS: OnceLock<WordSegmenterBorrowed<'static>> = OnceLock::new();
    WORDS.get_or_init(|| WordSegmenter::new_dictionary(Default::default()))
}

pub(crate) fn word_ranges(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut previous = 0;
    word_segmenter()
        .segment_str(text)
        .iter_with_word_type()
        .filter_map(move |(end, kind)| {
            let start = std::mem::replace(&mut previous, end);
            (start < end && kind.is_word_like()).then_some(start..end)
        })
}

pub(crate) fn paragraph_ranges(text: &str) -> impl Iterator<Item = (Range<usize>, usize)> + '_ {
    let mut start = 0;
    let mut chars = text.char_indices();
    let mut finished = false;
    std::iter::from_fn(move || {
        if finished {
            return None;
        }
        for (index, c) in chars.by_ref() {
            if is_line_break(c) {
                let consumed = if c == '\r' && text.as_bytes().get(index + 1) == Some(&b'\n') {
                    2
                } else {
                    c.len_utf8()
                };
                let content_start = std::mem::replace(&mut start, index + consumed);
                // Consume the LF of CRLF before inspecting the next paragraph.
                if consumed == 2 && c == '\r' {
                    chars.next();
                }
                return Some((content_start..index, start));
            }
        }
        finished = true;
        Some((start..text.len(), text.len()))
    })
}
