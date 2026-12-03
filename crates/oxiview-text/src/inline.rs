//! Captures visible inline reservations and visual span fragments after line breaking.

use crate::{TextBrush, TextLayout, TextSpan};
use oxiview_base::{Color, CornerRadii, Rect};
use parley::{GlyphRun, Layout, PositionedLayoutItem};
use skrifa::{
    MetadataProvider,
    instance::{LocationRef, NormalizedCoord, Size as FontSize},
};
use std::sync::Arc;

/// A reservation in a rich paragraph's logical text flow.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct InlineBoxSpec {
    /// Caller-provided identity preserved on the positioned box.
    pub id: u64,
    /// UTF-8 byte offset before which the box is inserted, including the end of the text.
    pub index: usize,
    /// Intrinsic width in logical points.
    pub width: f64,
    /// Intrinsic height in logical points.
    pub height: f64,
    /// Optional distance from the box's top edge to the line baseline. When `None`,
    /// the bottom edge aligns with the text baseline.
    pub baseline: Option<f64>,
}

/// Visible reservation in paragraph-local logical points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionedInlineBox {
    /// Identity from the reservation.
    pub id: u64,
    /// Rectangle after line breaking, bidi reordering, and alignment.
    pub rect: Rect,
}

/// Paint geometry of one contiguous visual fragment of a decorated span.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextSpanBox {
    /// Outer rectangle in paragraph-local logical points, including horizontal padding.
    pub rect: Rect,
    /// Optional straight sRGB fill behind the glyphs.
    pub background: Option<Color>,
    /// Optional straight sRGB outline.
    pub border_color: Option<Color>,
    /// Stroke width in logical points.
    pub border_width: f64,
    /// Clockwise corner radii in logical points, starting at the top left.
    pub corner_radii: CornerRadii,
}

#[derive(Default)]
pub(super) struct InlineGeometry {
    spans: Vec<TextSpanBox>,
    boxes: Vec<PositionedInlineBox>,
}

impl TextLayout {
    /// Returns decorations beneath the glyphs in paragraph-local logical points.
    pub fn span_boxes(&self) -> &[TextSpanBox] {
        self.inline.as_ref().map_or(&[], |g| g.spans.as_slice())
    }

    /// Returns visible reservations in visual line order, in paragraph-local logical points.
    pub fn inline_boxes(&self) -> &[PositionedInlineBox] {
        self.inline.as_ref().map_or(&[], |g| g.boxes.as_slice())
    }

    /// Returns the optical vertical midpoint of a single shaped line in paragraph-local points,
    /// measured halfway up each run's cap-height from its alphabetic baseline.
    pub fn optical_ink_center(&self) -> Option<f64> {
        if self.line_count() != 1 {
            return None;
        }
        let line = self.layout.lines().next()?;
        let mut weighted_sum = 0.0;
        let mut total_weight = 0.0;
        for (item, _) in crate::padding::items(line) {
            if let PositionedLayoutItem::GlyphRun(run) = item {
                if run.glyphs().next().is_none() {
                    continue;
                }
                let weight = f64::from(run.advance()).max(1.0);
                let baseline = f64::from(run.baseline());
                weighted_sum += (baseline - run_cap_half(&run)) * weight;
                total_weight += weight;
            }
        }
        (total_weight > 0.0).then(|| weighted_sum / total_weight)
    }

    /// Returns half the cap-height of the first shaped glyph run, if any.
    pub fn first_cap_half_height(&self) -> Option<f64> {
        for line in self.layout.lines() {
            for (item, _) in crate::padding::items(line) {
                if let PositionedLayoutItem::GlyphRun(run) = item {
                    return Some(run_cap_half(&run));
                }
            }
        }
        None
    }
}

fn run_cap_half(run: &GlyphRun<'_, TextBrush>) -> f64 {
    let shaped = run.run();
    let size = shaped.font_size();
    let font = shaped.font();
    let cap = skrifa::FontRef::from_index(font.data.as_ref(), font.index)
        .ok()
        .and_then(|face| {
            let coords: Vec<_> = shaped
                .normalized_coords()
                .iter()
                .copied()
                .map(|coord| NormalizedCoord::from_bits(coord.to_bits()))
                .collect();
            face.metrics(FontSize::new(size), LocationRef::new(&coords))
                .cap_height
        })
        .filter(|&h| h > 0.0 && h.is_finite())
        .map(f64::from)
        .unwrap_or_else(|| f64::from(size) * 0.72);
    cap * 0.5
}

impl InlineGeometry {
    pub(super) fn collect(layout: &Layout<TextBrush>, spans: &[TextSpan]) -> Option<Arc<Self>> {
        if layout.inline_boxes().len() == 0 && !spans.iter().any(|s| s.style.has_box()) {
            return None;
        }
        let mut geometry = Self::default();
        for line in layout.lines() {
            let metrics = line.metrics();
            let left = f64::from(metrics.inline_min_coord + metrics.offset);
            let right = left + f64::from(metrics.advance);
            let hanging = f64::from(metrics.hanging_advance);
            let bounds = if layout.is_rtl() {
                (left + hanging, right)
            } else {
                (left, right - hanging)
            };
            let mut previous = None;
            for (item, shift) in crate::padding::items(line) {
                match item {
                    PositionedLayoutItem::InlineBox(item) => {
                        geometry.boxes.push(PositionedInlineBox {
                            id: item.id,
                            rect: Rect::new(
                                f64::from(item.x) + shift,
                                f64::from(item.y),
                                f64::from(item.x) + shift + f64::from(item.width),
                                f64::from(item.y) + f64::from(item.height),
                            ),
                        });
                        previous = None;
                    }
                    PositionedLayoutItem::GlyphRun(run) => {
                        let span_id = run.style().brush.span;
                        let span = usize::from(span_id)
                            .checked_sub(1)
                            .and_then(|i| spans.get(i));
                        let Some(span) = span else {
                            previous = None;
                            continue;
                        };
                        let padding = span.style.horizontal_padding;
                        let x = f64::from(run.offset());
                        let left = x.max(bounds.0);
                        let right = (x + f64::from(run.advance())).min(bounds.1);
                        if right > left {
                            let top = f64::from(metrics.block_min_coord);
                            let bottom = f64::from(metrics.block_max_coord);
                            let left = left + shift - padding;
                            let right = right + shift + padding;
                            // Fallback fonts and bidi shaping can split a single visual span.
                            if previous == Some(span_id)
                                && let Some(last) = geometry.spans.last_mut()
                            {
                                last.rect = Rect::new(last.rect.origin().x(), top, right, bottom);
                            } else {
                                geometry.spans.push(TextSpanBox {
                                    rect: Rect::new(left, top, right, bottom),
                                    background: span.style.background,
                                    border_color: span.style.border_color,
                                    border_width: span.style.border_width,
                                    corner_radii: span.style.corner_radii,
                                });
                            }
                            previous = Some(span_id);
                        }
                    }
                }
            }
        }
        Some(Arc::new(geometry))
    }
}
