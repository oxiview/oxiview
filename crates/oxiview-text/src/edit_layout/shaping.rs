//! Captures visual line and grapheme geometry from each shaped paragraph.

use super::{Fragment, ParagraphShape, VisualLine};
use crate::{Affinity, Caret, TextLayout, TextStyle, edit::grapheme_boundaries};
use std::{ops::Range, sync::OnceLock};

impl ParagraphShape {
    pub(super) fn new(text: TextLayout, source: &str, style: &TextStyle) -> Self {
        let graphemes: Vec<_> = grapheme_boundaries(source).collect();
        let rtl = text.layout.is_rtl();
        let mut lines = Vec::new();
        for line in text.layout.lines() {
            let metrics = line.metrics();
            if metrics.block_min_coord == metrics.block_max_coord {
                continue;
            }
            let left = f64::from(metrics.offset + metrics.inline_min_coord);
            let mut right = left;
            let mut fragments = Vec::new();
            for run in line.runs() {
                for cluster in run.visual_clusters() {
                    let range = cluster.text_range();
                    let advance = f64::from(cluster.advance()).max(0.0);
                    let rtl = cluster.is_rtl();
                    split_fragment(&mut fragments, &graphemes, range, right, advance, rtl);
                    right += advance;
                }
            }
            let mut logical: Vec<_> = (0..fragments.len()).collect();
            // Runs are in visual order. This index preserves the logical side at a bidi split.
            logical.sort_unstable_by_key(|&index| fragments[index].range.start);
            lines.push(VisualLine {
                range: line.text_range(),
                top: f64::from(metrics.block_min_coord),
                bottom: f64::from(metrics.block_max_coord),
                left,
                right,
                fragments,
                logical,
            });
        }
        let height = lines
            .last()
            .map_or(style.font_size * style.line_height, |line| line.bottom);
        if lines.is_empty() {
            lines.push(VisualLine {
                range: 0..source.len(),
                top: 0.0,
                bottom: height,
                left: 0.0,
                right: 0.0,
                fragments: Vec::new(),
                logical: Vec::new(),
            });
        }
        let left = lines.iter().map(|line| line.left).fold(0.0_f64, f64::min);
        let right = lines.iter().map(|line| line.right).fold(0.0_f64, f64::max);
        Self {
            text,
            lines,
            graphemes,
            word_boundaries: OnceLock::new(),
            rtl,
            height,
            left,
            right,
        }
    }

    pub(super) fn snap(&self, caret: Caret) -> Caret {
        let offset = match self.graphemes.binary_search(&caret.offset) {
            Ok(_) => caret.offset,
            Err(index) => {
                let index = if caret.affinity == Affinity::Downstream {
                    index.saturating_sub(1)
                } else {
                    index
                };
                self.graphemes
                    .get(index)
                    .copied()
                    .unwrap_or(self.text.layout.text_len())
            }
        };
        Caret::with_affinity(offset, caret.affinity)
    }

    pub(super) fn line_at_offset(&self, caret: Caret) -> usize {
        let index = self
            .lines
            .partition_point(|line| line.range.start <= caret.offset)
            .saturating_sub(1);
        if caret.affinity == Affinity::Upstream
            && index > 0
            && self.lines[index - 1].range.end == caret.offset
        {
            index - 1
        } else {
            index
        }
    }

    pub(super) fn caret_at_x(&self, line_index: usize, x: f64) -> Caret {
        let line = &self.lines[line_index];
        let index = line
            .fragments
            .partition_point(|fragment| fragment.right < x);
        let caret = line.fragments.get(index).map_or_else(
            || line.edge(true),
            |fragment| fragment.edge(x > (fragment.left + fragment.right) * 0.5),
        );
        self.snap(caret)
    }
}

impl VisualLine {
    pub(super) fn edge(&self, right: bool) -> Caret {
        let fragment = if right {
            self.fragments.last()
        } else {
            self.fragments.first()
        };
        fragment.map_or(Caret::new(self.range.start), |fragment| {
            fragment.edge(right)
        })
    }

    pub(super) fn x(&self, caret: Caret) -> f64 {
        let index = self
            .logical
            .partition_point(|&i| self.fragments[i].range.start < caret.offset);
        let previous = index
            .checked_sub(1)
            .map(|i| &self.fragments[self.logical[i]]);
        let next = self.logical.get(index).map(|&i| &self.fragments[i]);
        match (caret.affinity, previous, next) {
            (Affinity::Upstream, Some(fragment), _) | (_, Some(fragment), None) => {
                if fragment.rtl {
                    fragment.left
                } else {
                    fragment.right
                }
            }
            (_, _, Some(fragment)) => {
                if fragment.rtl {
                    fragment.right
                } else {
                    fragment.left
                }
            }
            _ => self.left,
        }
    }
}

fn split_fragment(
    fragments: &mut Vec<Fragment>,
    boundaries: &[usize],
    range: Range<usize>,
    left: f64,
    advance: f64,
    rtl: bool,
) {
    let first = boundaries.partition_point(|&offset| offset <= range.start);
    let last = boundaries.partition_point(|&offset| offset < range.end);
    let interior = &boundaries[first..last.max(first)];
    let count = interior.len() + 1;
    if count == 1 {
        fragments.push(Fragment {
            range,
            left,
            right: left + advance,
            rtl,
        });
        return;
    }
    // Parley normally supplies one cluster per grapheme. Subdivide a shaped
    // cluster if Unicode segmentation supplies additional insertion positions.
    let cuts = std::iter::once(range.start)
        .chain(interior.iter().copied())
        .chain(std::iter::once(range.end));
    let mut ranges = cuts
        .clone()
        .zip(cuts.skip(1))
        .map(|(start, end)| start..end)
        .collect::<Vec<_>>();
    if rtl {
        ranges.reverse();
    }
    let width = advance / count as f64;
    let mut x = left;
    for range in ranges {
        fragments.push(Fragment {
            range,
            left: x,
            right: x + width,
            rtl,
        });
        x += width;
    }
}
