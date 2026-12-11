//! Grapheme-aligned password masking and bidirectional byte-offset mapping.
//!
//! Each grapheme cluster in the real text maps to one [`MASK_CHAR`] (`'•'`) so
//! layout, caret geometry, selection rectangles, and pointer hit-testing stay
//! aligned without exposing plaintext to shaping or platform snapshots.

use super::{Caret, Selection, boundaries::grapheme_boundaries};
use std::ops::Range;

/// Bullet glyph used to mask each grapheme cluster in secure text editors.
pub const MASK_CHAR: char = '•';

const MASK_LEN: usize = MASK_CHAR.len_utf8();

/// Masked display representation paired with real UTF-8 grapheme boundaries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaskedText {
    masked: String,
    real_boundaries: Vec<usize>,
}

impl MaskedText {
    /// Builds a masked bullet string with one [`MASK_CHAR`] per grapheme cluster in `real`.
    #[must_use]
    pub fn new(real: &str) -> Self {
        let mut real_boundaries: Vec<usize> = grapheme_boundaries(real).collect();
        if real_boundaries.is_empty() {
            real_boundaries.push(0);
        }
        let graphemes = real_boundaries.len().saturating_sub(1);
        let mut masked = String::with_capacity(graphemes.saturating_mul(MASK_LEN));
        for _ in 0..graphemes {
            masked.push(MASK_CHAR);
        }
        Self {
            masked,
            real_boundaries,
        }
    }

    /// Returns the masked display string composed exclusively of [`MASK_CHAR`].
    #[must_use]
    pub fn text(&self) -> &str {
        &self.masked
    }

    /// Maps a UTF-8 byte offset in the real text to the corresponding byte offset in [`Self::text`].
    #[must_use]
    pub fn real_to_masked_offset(&self, real_offset: usize) -> usize {
        let max_index = self.real_boundaries.len().saturating_sub(1);
        let index = self
            .real_boundaries
            .partition_point(|&boundary| boundary < real_offset)
            .min(max_index);
        index.saturating_mul(MASK_LEN)
    }

    /// Maps a UTF-8 byte offset in [`Self::text`] back to a grapheme boundary in the real text.
    #[must_use]
    pub fn masked_to_real_offset(&self, masked_offset: usize) -> usize {
        let max_index = self.real_boundaries.len().saturating_sub(1);
        let index = (masked_offset / MASK_LEN).min(max_index);
        self.real_boundaries.get(index).copied().unwrap_or_default()
    }

    /// Maps a caret in real text coordinates to masked display coordinates.
    #[must_use]
    pub fn real_to_masked_caret(&self, caret: Caret) -> Caret {
        Caret::with_affinity(self.real_to_masked_offset(caret.offset), caret.affinity)
    }

    /// Maps a caret in masked display coordinates back to real text coordinates.
    #[must_use]
    pub fn masked_to_real_caret(&self, caret: Caret) -> Caret {
        Caret::with_affinity(self.masked_to_real_offset(caret.offset), caret.affinity)
    }

    /// Maps a UTF-8 byte range in real text coordinates to masked display coordinates.
    #[must_use]
    pub fn real_to_masked_range(&self, range: Range<usize>) -> Range<usize> {
        let start = self.real_to_masked_offset(range.start);
        let end = self.real_to_masked_offset(range.end).max(start);
        start..end
    }

    /// Maps a UTF-8 byte range in masked display coordinates back to real text coordinates.
    #[must_use]
    pub fn masked_to_real_range(&self, range: Range<usize>) -> Range<usize> {
        let start = self.masked_to_real_offset(range.start);
        let end = self.masked_to_real_offset(range.end).max(start);
        start..end
    }

    /// Maps a selection in real text coordinates to masked display coordinates.
    #[must_use]
    pub fn real_to_masked_selection(&self, selection: Selection) -> Selection {
        Selection {
            anchor: self.real_to_masked_caret(selection.anchor),
            active: self.real_to_masked_caret(selection.active),
        }
    }

    /// Maps a selection in masked display coordinates back to real text coordinates.
    #[must_use]
    pub fn masked_to_real_selection(&self, selection: Selection) -> Selection {
        Selection {
            anchor: self.masked_to_real_caret(selection.anchor),
            active: self.masked_to_real_caret(selection.active),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masked_text_maps_ascii_and_multibyte_graphemes_bidirectionally() {
        let real = "a\u{0301}👍z";
        let masked = MaskedText::new(real);
        assert_eq!(masked.text(), "•••");
        assert_eq!(masked.real_to_masked_offset(0), 0);
        assert_eq!(masked.real_to_masked_offset(3), 3);
        assert_eq!(masked.real_to_masked_offset(7), 6);
        assert_eq!(masked.real_to_masked_offset(8), 9);
        assert_eq!(masked.masked_to_real_offset(0), 0);
        assert_eq!(masked.masked_to_real_offset(3), 3);
        assert_eq!(masked.masked_to_real_offset(6), 7);
        assert_eq!(masked.masked_to_real_offset(9), 8);
        assert_eq!(masked.real_to_masked_range(3..7), 3..6);
        assert_eq!(masked.masked_to_real_range(3..6), 3..7);
    }

    #[test]
    fn masked_text_handles_empty_input() {
        let masked = MaskedText::new("");
        assert_eq!(masked.text(), "");
        assert_eq!(masked.real_to_masked_offset(0), 0);
        assert_eq!(masked.masked_to_real_offset(0), 0);
        assert_eq!(masked.real_to_masked_range(0..0), 0..0);
        assert_eq!(masked.masked_to_real_range(0..0), 0..0);
    }
}
