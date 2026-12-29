//! Maps the displayed clusters of a static paragraph back to selectable source bytes.

use crate::{RichText, TextBrush, TextLayout, edit, padding};
use oxiview_base::{Point, Rect};
use parley::Line;
use std::{ops::Range, sync::OnceLock};

/// Rewrapping shares both the public source and the shaper's inline-object byte space.
pub(super) struct SelectionSource {
    original: RichText,
    expanded: Option<RichText>,
    graphemes: OnceLock<Vec<usize>>,
}

impl SelectionSource {
    pub(super) fn new(original: RichText) -> Self {
        Self {
            expanded: original.with_object_characters(),
            original,
            graphemes: OnceLock::new(),
        }
    }

    pub(super) fn shaped(&self) -> &RichText {
        self.expanded.as_ref().unwrap_or(&self.original)
    }

    pub(super) fn offset(&self, shaped: usize) -> usize {
        let boxes = self.shaped().inline_boxes();
        let count = boxes.partition_point(|spec| spec.index < shaped);
        // Synthetic object characters consume no bytes in the caller's string.
        let bytes = '\u{fffc}'.len_utf8();
        let hidden = count.checked_sub(1).map_or(0, |last| {
            last * bytes + (shaped - boxes[last].index).min(bytes)
        });
        (shaped - hidden).min(self.original.as_str().len())
    }

    fn snap(&self, offset: usize, after: bool) -> usize {
        if offset == 0 || offset == self.original.as_str().len() {
            return offset;
        }
        let stops = self
            .graphemes
            .get_or_init(|| edit::grapheme_boundaries(self.original.as_str()).collect());
        match stops.binary_search(&offset) {
            Ok(_) => offset,
            Err(index) if after => stops.get(index).copied().unwrap_or(offset),
            Err(index) => stops[index.saturating_sub(1)],
        }
    }
}

impl TextLayout {
    /// Original UTF-8 source addressed by the selection and hit-test offsets.
    /// Inline object placeholders introduced during shaping are excluded.
    pub fn source_text(&self) -> &str {
        self.reflow.source().original.as_str()
    }

    /// Returns the nearest source UTF-8 grapheme boundary at a position in logical
    /// points relative to the top left of this paragraph. A truncation marker
    /// maps to the end of the visible source prefix.
    pub fn hit_test_point(&self, point: Point) -> usize {
        let Some((line, mut hit)) = self.cluster_at(point) else {
            return self.selectable_end();
        };
        let source = self.reflow.source();
        let full = source.snap(hit.range.start, false)
            ..source.snap(hit.range.end, true).min(self.selectable_end());
        if full != hit.range {
            // A font or style boundary can split a single extended grapheme
            // into several shaped clusters. Only its two outer edges are carets.
            for part in self.clusters(line) {
                if part.range.start < full.end && full.start < part.range.end {
                    hit.left = hit.left.min(part.left);
                    hit.right = hit.right.max(part.right);
                }
            }
        }
        let after = (point.x() > hit.left.midpoint(hit.right)) != hit.rtl;
        if after && !hit.hard_break {
            full.end
        } else {
            full.start
        }
    }

    /// Returns the Unicode word segment containing a source byte, including
    /// punctuation and whitespace segments. At or beyond the visible end,
    /// returns the last visible segment. Empty layouts return an empty range.
    pub fn word_range_at(&self, byte_offset: usize) -> Range<usize> {
        let source = self.reflow.source().original.as_str();
        let visible = source.get(..self.selectable_end()).unwrap_or_default();
        let byte = byte_offset.min(visible.len().saturating_sub(1));
        let mut start = 0;
        for end in edit::word_segmenter().segment_str(visible) {
            if end > byte {
                return start..end;
            }
            start = end;
        }
        start..start
    }

    /// Returns the source paragraph containing a byte offset. Soft wraps stay in
    /// the paragraph and the terminating hard line break is excluded.
    pub fn paragraph_range_at(&self, byte_offset: usize) -> Range<usize> {
        let text = self.reflow.source().original.as_str();
        let byte = byte_offset.min(text.len());
        edit::paragraph_ranges(text)
            .find(|(range, next)| byte < *next || range.end == text.len())
            .map_or(text.len()..text.len(), |(range, _)| range)
    }

    /// Returns the word segment under a double-click in paragraph-local logical
    /// points. Both halves of its final grapheme belong to the same word.
    pub fn word_range_at_point(&self, point: Point) -> Range<usize> {
        let Some((_, hit)) = self.cluster_at(point) else {
            let end = self.selectable_end();
            return end..end;
        };
        if hit.range.is_empty() {
            return hit.range;
        }
        self.word_range_at(hit.range.start)
    }

    /// Returns the selected visual fragments in paragraph-local logical points,
    /// separated at line wraps and discontiguous bidirectional runs. Ranges
    /// are in original UTF-8 bytes. Hidden text and synthetic markers add no ink.
    pub fn selection_rects(&self, range: Range<usize>) -> Vec<Rect> {
        let mut result = Vec::new();
        if range.is_empty() || range.start >= self.selectable_end() {
            return result;
        }
        let source = self.reflow.source();
        for line in self.layout.lines() {
            let line_range = line.text_range();
            if source.offset(line_range.end) <= range.start
                || source.offset(line_range.start) >= range.end
            {
                continue;
            }
            let metrics = line.metrics();
            let top = f64::from(metrics.block_min_coord);
            let bottom = f64::from(metrics.block_max_coord);
            let mut fragment: Option<Range<f64>> = None;
            for hit in self.clusters(line) {
                if hit.range.is_empty()
                    || hit.range.start >= range.end
                    || hit.range.end <= range.start
                {
                    continue;
                }
                let span = hit.highlight(bottom - top);
                if span.is_empty() {
                    continue;
                }
                if let Some(current) = &mut fragment
                    && span.start <= current.end
                {
                    current.start = current.start.min(span.start);
                    current.end = current.end.max(span.end);
                } else if let Some(previous) = fragment.replace(span) {
                    result.push(Rect::new(previous.start, top, previous.end, bottom));
                }
            }
            if let Some(span) = fragment {
                result.push(Rect::new(span.start, top, span.end, bottom));
            }
        }
        result
    }

    fn selectable_end(&self) -> usize {
        self.reflow.source().snap(self.visible_end, false)
    }

    fn cluster_at(&self, point: Point) -> Option<(Line<'_, TextBrush>, VisualCluster)> {
        let y = point.y().max(0.0).min(self.size.height()) as f32;
        let mut indices = 0..self.layout.len();
        while indices.start < indices.end {
            let mid = indices.start.midpoint(indices.end);
            if self.layout.get(mid)?.metrics().block_max_coord <= y {
                indices.start = mid + 1;
            } else {
                indices.end = mid;
            }
        }
        let line = self
            .layout
            .get(indices.start.min(self.layout.len().saturating_sub(1)))?;
        // Span padding can leave a gap between adjacent clusters. Compare edge
        // distances there so both halves of the gap have a stable target.
        let mut previous: Option<VisualCluster> = None;
        for hit in self.clusters(line) {
            if point.x() <= hit.right {
                if let Some(last) = previous
                    && point.x() < last.right.midpoint(hit.left)
                {
                    return Some((line, last));
                }
                return Some((line, hit));
            }
            previous = Some(hit);
        }
        previous.map(|hit| (line, hit))
    }

    fn clusters<'a>(
        &'a self,
        line: Line<'a, TextBrush>,
    ) -> impl Iterator<Item = VisualCluster> + 'a {
        let source = self.reflow.source();
        let visible_end = self.selectable_end();
        let mut shift = padding::cluster_shifts(line);
        let metrics = line.metrics();
        let mut x = f64::from(metrics.offset + metrics.inline_min_coord);
        line.runs()
            .flat_map(|run| run.visual_clusters())
            .map(move |cluster| {
                let range = cluster.text_range();
                let is_object = source
                    .shaped()
                    .inline_boxes()
                    .binary_search_by_key(&range.start, |b| b.index)
                    .is_ok();
                let delta = shift((!is_object).then(|| cluster.style().brush));
                let left = x + delta;
                x += f64::from(cluster.advance());
                VisualCluster {
                    range: source.offset(range.start).min(visible_end)
                        ..source.offset(range.end).min(visible_end),
                    left,
                    right: x + delta,
                    rtl: cluster.is_rtl(),
                    hard_break: cluster.is_hard_line_break(),
                }
            })
    }
}

struct VisualCluster {
    range: Range<usize>,
    left: f64,
    right: f64,
    rtl: bool,
    hard_break: bool,
}

impl VisualCluster {
    fn highlight(&self, line_height: f64) -> Range<f64> {
        if self.hard_break && self.left == self.right {
            // A hard break has no advance. Mark the writing-direction end
            // of the line so selecting just the newline remains visible.
            let width = line_height * 0.25;
            if self.rtl {
                return self.left - width..self.left;
            }
            return self.right..self.right + width;
        }
        self.left..self.right
    }
}
