//! Builds cached editable text geometry in logical content coordinates. Shaping runs on the
//! owning text-system thread.

mod selection;
mod shaping;

use crate::{
    Affinity, Caret, Error, GlyphDraw, Selection, TextLayout, TextShaping, TextStyle, TextSystem,
    edit::{paragraph_ranges, word_ranges},
};
use oxiview_base::{Affine, Color, Point, Rect, Size};
use std::{
    ops::Range,
    sync::{Arc, OnceLock},
};

const CARET_WIDTH: f64 = 1.0;

/// Cached text drawing and editing geometry in one logical content coordinate space.
#[derive(Clone)]
pub struct EditLayout(Arc<EditLayoutData>);

struct EditLayoutData {
    source: Box<str>,
    style: TextStyle,
    shaping: TextShaping,
    width: Option<f64>,
    paragraphs: Vec<Paragraph>,
    lines: usize,
    bounds: Rect,
}

struct Paragraph {
    start: usize,
    break_end: usize,
    top: f64,
    first_line: usize,
    shape: Arc<ParagraphShape>,
}

struct ParagraphShape {
    text: TextLayout,
    lines: Vec<VisualLine>,
    graphemes: Vec<usize>,
    word_boundaries: OnceLock<Vec<usize>>,
    rtl: bool,
    height: f64,
    left: f64,
    right: f64,
}

struct VisualLine {
    range: Range<usize>,
    top: f64,
    bottom: f64,
    left: f64,
    right: f64,
    fragments: Vec<Fragment>,
    logical: Vec<usize>,
}

struct Fragment {
    range: Range<usize>,
    left: f64,
    right: f64,
    rtl: bool,
}

impl Fragment {
    fn edge(&self, right: bool) -> Caret {
        if right == self.rtl {
            Caret::new(self.range.start)
        } else {
            Caret::with_affinity(self.range.end, Affinity::Upstream)
        }
    }

    fn paint_rect(&self, top: f64, bottom: f64) -> Rect {
        Rect::new(
            self.left,
            top,
            self.right.max(self.left + CARET_WIDTH),
            bottom,
        )
    }
}

#[derive(Clone, Copy)]
struct LineAddress {
    paragraph: usize,
    line: usize,
}
impl TextSystem {
    /// Shapes editable paragraphs using the same internal text layout used for drawing.
    ///
    /// # Errors
    /// Returns an error for invalid width or style, invalid shaped geometry, or missing fonts.
    pub fn layout_editable(
        &mut self,
        source: &str,
        style: &TextStyle,
        width: Option<f64>,
    ) -> Result<EditLayout, Error> {
        self.layout_editable_with_shaping(None, source, style, TextShaping::default(), width)
    }

    /// Reuses unchanged paragraph shapes and rewraps them when only the width changes.
    ///
    /// # Errors
    /// Returns an error for invalid width or style, invalid shaped geometry, or missing fonts.
    pub fn update_editable_layout(
        &mut self,
        previous: &EditLayout,
        source: &str,
        style: &TextStyle,
        width: Option<f64>,
    ) -> Result<EditLayout, Error> {
        self.layout_editable_with_shaping(
            Some(previous),
            source,
            style,
            TextShaping::default(),
            width,
        )
    }

    /// Shapes editable text with explicit typography, optionally reusing a previous layout.
    ///
    /// # Errors
    /// Returns an error for invalid shaping inputs, invalid shaped geometry, or missing fonts.
    pub fn layout_editable_with_shaping(
        &mut self,
        previous: Option<&EditLayout>,
        source: &str,
        style: &TextStyle,
        shaping: TextShaping,
        width: Option<f64>,
    ) -> Result<EditLayout, Error> {
        let previous = previous.filter(|old| &old.0.style == style && old.0.shaping == shaping);
        if let Some(old) = previous
            && old.0.source.as_ref() == source
            && old.0.width == width
        {
            return Ok(old.clone());
        }
        self.build_edit_layout(previous, source, style, shaping, width)
    }

    fn build_edit_layout(
        &mut self,
        previous: Option<&EditLayout>,
        source: &str,
        style: &TextStyle,
        shaping: TextShaping,
        width: Option<f64>,
    ) -> Result<EditLayout, Error> {
        let ranges = paragraph_ranges(source).collect::<Vec<_>>();
        let (prefix, suffix) = previous.map_or((0, 0), |old| {
            let old_paragraphs = &old.0.paragraphs;
            let matching = |(range, _): &(Range<usize>, usize), paragraph: &Paragraph| {
                old.0.source[paragraph.content_range()] == source[range.clone()]
            };
            let prefix = ranges
                .iter()
                .zip(old_paragraphs)
                .take_while(|(new, old)| matching(new, old))
                .count();
            let suffix = ranges[prefix..]
                .iter()
                .rev()
                .zip(old_paragraphs[prefix..].iter().rev())
                .take_while(|(new, old)| matching(new, old))
                .count();
            (prefix, suffix)
        });
        let mut paragraphs = Vec::with_capacity(ranges.len());
        let mut top = 0.0;
        let mut first_line = 0;
        let mut left: f64 = 0.0;
        let mut right: f64 = 0.0;
        let count = ranges.len();
        let break_width = style.font_size * 0.4;
        for (index, (range, break_end)) in ranges.into_iter().enumerate() {
            let paragraph_text = &source[range.clone()];
            let cached = previous.and_then(|old| {
                if index < prefix {
                    old.0.paragraphs.get(index)
                } else if count - index <= suffix {
                    old.0
                        .paragraphs
                        .get(old.0.paragraphs.len() - (count - index))
                } else {
                    None
                }
            });
            let shape = match cached {
                Some(paragraph) if previous.is_some_and(|old| old.0.width == width) => {
                    paragraph.shape.clone()
                }
                Some(paragraph) => Arc::new(ParagraphShape::new(
                    paragraph.shape.text.rewrap(width)?,
                    paragraph_text,
                    style,
                )),
                None => Arc::new(ParagraphShape::new(
                    self.layout_paragraph(
                        crate::ParagraphSource::Editable(paragraph_text),
                        style,
                        shaping,
                        width,
                    )?,
                    paragraph_text,
                    style,
                )),
            };
            left = left.min(shape.left);
            right = right.max(shape.right + CARET_WIDTH);
            let paragraph = Paragraph {
                start: range.start,
                break_end,
                top,
                first_line,
                shape,
            };
            if let Some(rect) = paragraph.break_rect(break_width) {
                let [x0, _, x1, _] = rect.edges();
                left = left.min(x0);
                right = right.max(x1);
            }
            top += paragraph.shape.height;
            first_line += paragraph.shape.lines.len();
            paragraphs.push(paragraph);
        }
        if ![left, right, top].into_iter().all(f64::is_finite) {
            return Err(Error::InvalidInput);
        }
        Ok(EditLayout(Arc::new(EditLayoutData {
            source: source.into(),
            style: style.clone(),
            shaping,
            width,
            paragraphs,
            lines: first_line,
            bounds: Rect::new(left, 0.0, right, top),
        })))
    }

    /// Draws only the lines intersecting the supplied vertical interval in layout space.
    ///
    /// # Errors
    /// Returns an error for invalid local coordinates or transform, an unsupported font or
    /// glyph, or a raster conversion failure.
    pub fn editable_glyph_draws(
        &mut self,
        layout: &EditLayout,
        origin: Point,
        local_to_device: Affine,
        visible_y: Range<f64>,
    ) -> Result<Vec<GlyphDraw>, Error> {
        self.editable_glyph_draws_with_color(layout, origin, local_to_device, visible_y, None)
    }

    /// Draws visible editable glyphs with an optional foreground override.
    ///
    /// The override reuses the shaped layout and preserves color-glyph RGB.
    ///
    /// # Errors
    /// Returns an error for invalid local coordinates or transform, an unsupported font or
    /// glyph, or a raster conversion failure.
    pub fn editable_glyph_draws_with_color(
        &mut self,
        layout: &EditLayout,
        origin: Point,
        local_to_device: Affine,
        visible_y: Range<f64>,
        foreground: Option<Color>,
    ) -> Result<Vec<GlyphDraw>, Error> {
        if foreground.is_some_and(|color| !super::valid_color(color)) {
            return Err(Error::InvalidInput);
        }
        let mut glyphs = Vec::new();
        for paragraph in layout.paragraphs_for_y(&visible_y) {
            let range = paragraph.lines_for_y(&visible_y);
            let origin = Point::new(origin.x(), origin.y() + paragraph.top);
            // Include a neighboring line when ink can extend beyond the line box.
            let lines = range.start.saturating_sub(1)..range.end.saturating_add(1);
            glyphs.extend(self.glyph_draws_in_lines(
                &paragraph.shape.text,
                origin,
                local_to_device,
                lines,
                foreground,
            )?);
        }
        Ok(glyphs)
    }

    /// Draws visible editable glyphs as resolution-independent vector outlines.
    ///
    /// Outline and color-paint faces emit [`GlyphDraw::Vector`] or [`GlyphDraw::Path`]
    /// regardless of font size, while bitmap-only faces select their strike from
    /// `display_scale` (physical pixels per logical point after ancestor stretch).
    ///
    /// # Errors
    /// Returns an error for invalid local coordinates, a non-positive or non-finite
    /// `display_scale`, an invalid foreground color, or an unsupported font or glyph.
    pub fn editable_vector_glyph_draws_with_color(
        &mut self,
        layout: &EditLayout,
        origin: Point,
        display_scale: f64,
        visible_y: Range<f64>,
        foreground: Option<Color>,
    ) -> Result<Vec<GlyphDraw>, Error> {
        if foreground.is_some_and(|color| !super::valid_color(color)) {
            return Err(Error::InvalidInput);
        }
        let mut glyphs = Vec::new();
        for paragraph in layout.paragraphs_for_y(&visible_y) {
            let range = paragraph.lines_for_y(&visible_y);
            let origin = Point::new(origin.x(), origin.y() + paragraph.top);
            let lines = range.start.saturating_sub(1)..range.end.saturating_add(1);
            glyphs.extend(self.vector_glyph_draws_in_lines(
                &paragraph.shape.text,
                origin,
                display_scale,
                lines,
                foreground,
            )?);
        }
        Ok(glyphs)
    }
}

impl EditLayout {
    /// Full scrollable bounds, including the caret width and hanging whitespace.
    pub fn bounds(&self) -> Rect {
        self.0.bounds
    }

    /// Logical extent occupied by the editable text.
    pub fn size(&self) -> Size {
        self.bounds().size()
    }

    /// Includes both visual wraps and the empty line after a trailing newline.
    pub fn line_count(&self) -> usize {
        self.0.lines
    }

    /// Nearest visual caret on the hit line.
    pub fn hit_test(&self, point: Point) -> Caret {
        let paragraph = &self.0.paragraphs[self.paragraph_at_y(point.y())];
        let index = paragraph.line_at_y(point.y());
        paragraph.global_caret(paragraph.shape.caret_at_x(index, point.x()))
    }

    /// Logical caret rectangle on the side identified by its affinity.
    pub fn caret_rect(&self, caret: Caret) -> Option<Rect> {
        let resolved = self.resolve(caret)?;
        let (paragraph, line) = self.line(resolved.address);
        let x = line.x(resolved.caret);
        Some(Rect::new(
            x,
            paragraph.top + line.top,
            x + CARET_WIDTH,
            paragraph.top + line.bottom,
        ))
    }

    /// Moves one visual caret to the left or right, crossing wraps when needed.
    pub fn move_visual(&self, caret: Caret, forward: bool) -> Caret {
        let Some(resolved) = self.resolve(caret) else {
            return caret;
        };
        let (paragraph, line) = self.line(resolved.address);
        let x = line.x(resolved.caret);
        let local = if forward {
            let next = line
                .fragments
                .partition_point(|fragment| fragment.right <= x);
            line.fragments.get(next).map(|fragment| fragment.edge(true))
        } else {
            let previous = line.fragments.partition_point(|fragment| fragment.left < x);
            previous
                .checked_sub(1)
                .and_then(|index| line.fragments.get(index))
                .map(|fragment| fragment.edge(false))
        };
        if let Some(local) = local {
            return paragraph.global_caret(paragraph.shape.snap(local));
        }
        let toward_next_line = forward != paragraph.shape.rtl;
        let Some(adjacent) = self.adjacent(resolved.address, toward_next_line) else {
            return caret;
        };
        let (target, line) = self.line(adjacent);
        let edge = line.edge(!forward);
        target.global_caret(target.shape.snap(edge))
    }

    /// Moves visually by one word. Separators are crossed to reach a word end.
    pub fn move_word(&self, caret: Caret, forward: bool) -> Caret {
        let mut current = caret;
        // An affinity change can revisit the same byte on another visual edge.
        // Each nonempty visual movement crosses at least one grapheme or wrap.
        for _ in 0..self.0.source.len().saturating_add(self.0.lines) {
            let next = self.move_visual(current, forward);
            if next == current {
                return current;
            }
            let paragraph = &self.0.paragraphs[self.paragraph_at_offset(next.offset)];
            let local_offset = next.offset - paragraph.start;
            let boundaries = paragraph.shape.word_boundaries.get_or_init(|| {
                word_ranges(&self.0.source[paragraph.content_range()])
                    .flat_map(|word| [word.start, word.end])
                    .collect()
            });
            if next.offset != caret.offset && boundaries.binary_search(&local_offset).is_ok() {
                return next;
            }
            current = next;
        }
        current
    }

    /// Chooses the corresponding horizontal position on the adjacent visual line.
    pub fn move_vertical(&self, caret: Caret, down: bool, desired_x: f64) -> Caret {
        let Some(resolved) = self.resolve(caret) else {
            return caret;
        };
        let Some(adjacent) = self.adjacent(resolved.address, down) else {
            return caret;
        };
        let (paragraph, _) = self.line(adjacent);
        paragraph.global_caret(paragraph.shape.caret_at_x(adjacent.line, desired_x))
    }

    /// Visual leading or trailing edge of the current wrapped line.
    pub fn line_edge(&self, caret: Caret, end: bool) -> Caret {
        let Some(resolved) = self.resolve(caret) else {
            return caret;
        };
        let (paragraph, line) = self.line(resolved.address);
        paragraph.global_caret(paragraph.shape.snap(line.edge(end != paragraph.shape.rtl)))
    }

    /// Collapses a nonempty selection toward the visually requested side.
    pub fn selection_edge(&self, selection: Selection, right: bool) -> Caret {
        let a = self.caret_rect(selection.anchor).map(|r| r.origin());
        let b = self.caret_rect(selection.active).map(|r| r.origin());
        if let Some((a, b)) = a.zip(b) {
            let active_is_right = (a.y(), a.x()) <= (b.y(), b.x());
            if active_is_right == right {
                return selection.active;
            }
        }
        selection.anchor
    }

    fn line(&self, address: LineAddress) -> (&Paragraph, &VisualLine) {
        let paragraph = &self.0.paragraphs[address.paragraph];
        (paragraph, &paragraph.shape.lines[address.line])
    }

    fn adjacent(&self, address: LineAddress, next: bool) -> Option<LineAddress> {
        let (paragraph, _) = self.line(address);
        let line = paragraph.first_line + address.line;
        let target = if next {
            line.checked_add(1)?
        } else {
            line.checked_sub(1)?
        };
        if target >= self.0.lines {
            return None;
        }
        let paragraph = self
            .0
            .paragraphs
            .partition_point(|paragraph| paragraph.first_line <= target)
            - 1;
        Some(LineAddress {
            paragraph,
            line: target - self.0.paragraphs[paragraph].first_line,
        })
    }

    fn paragraphs_for_y(&self, visible_y: &Range<f64>) -> &[Paragraph] {
        let start = self
            .0
            .paragraphs
            .partition_point(|p| p.top + p.shape.height <= visible_y.start);
        let end = self
            .0
            .paragraphs
            .partition_point(|p| p.top < visible_y.end)
            .max(start);
        &self.0.paragraphs[start..end]
    }

    fn paragraph_at_y(&self, y: f64) -> usize {
        self.0
            .paragraphs
            .partition_point(|p| p.top <= y)
            .saturating_sub(1)
    }

    fn paragraph_at_offset(&self, offset: usize) -> usize {
        self.0
            .paragraphs
            .partition_point(|p| p.start <= offset)
            .saturating_sub(1)
    }

    fn resolve(&self, caret: Caret) -> Option<ResolvedCaret> {
        if !self.0.source.is_char_boundary(caret.offset) {
            return None;
        }
        let index = self.paragraph_at_offset(caret.offset);
        let paragraph = &self.0.paragraphs[index];
        let local = Caret::with_affinity(
            (caret.offset - paragraph.start).min(paragraph.shape.text.layout.text_len()),
            caret.affinity,
        );
        let caret = paragraph.shape.snap(local);
        let line = paragraph.shape.line_at_offset(caret);
        Some(ResolvedCaret {
            address: LineAddress {
                paragraph: index,
                line,
            },
            caret,
        })
    }
}

struct ResolvedCaret {
    address: LineAddress,
    caret: Caret,
}

impl Paragraph {
    fn content_range(&self) -> Range<usize> {
        self.start..self.start + self.shape.text.layout.text_len()
    }

    fn global_caret(&self, caret: Caret) -> Caret {
        Caret::with_affinity(self.start + caret.offset, caret.affinity)
    }

    fn line_at_y(&self, y: f64) -> usize {
        self.shape
            .lines
            .partition_point(|line| line.top <= y - self.top)
            .saturating_sub(1)
    }

    fn lines_for_y(&self, visible_y: &Range<f64>) -> Range<usize> {
        let start = self
            .shape
            .lines
            .partition_point(|line| self.top + line.bottom <= visible_y.start);
        let end = self
            .shape
            .lines
            .partition_point(|line| self.top + line.top < visible_y.end)
            .max(start);
        start..end
    }

    fn break_rect(&self, width: f64) -> Option<Rect> {
        let end = self.shape.text.layout.text_len();
        if self.start + end == self.break_end {
            return None;
        }
        let last = self.shape.lines.last()?;
        let x = last.x(Caret::with_affinity(end, Affinity::Upstream));
        let left = if self.shape.rtl { x - width } else { x };
        Some(Rect::new(
            left,
            self.top + last.top,
            left + width,
            self.top + last.bottom,
        ))
    }
}

#[cfg(test)]
mod tests;
