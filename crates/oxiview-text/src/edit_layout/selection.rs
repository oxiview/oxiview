//! Projects UTF-8 selections and visible ranges into logical content rectangles.

use super::EditLayout;
use crate::Caret;
use oxiview_base::Rect;
use std::ops::Range;

impl EditLayout {
    /// Disjoint visual rectangles covering a UTF-8 range.
    pub fn selection_rects(&self, range: Range<usize>) -> Vec<Rect> {
        self.selection_rects_inner(range, None)
    }

    /// Selection rectangles on the lines intersecting a vertical viewport.
    pub fn visible_selection_rects(&self, range: Range<usize>, visible_y: Range<f64>) -> Vec<Rect> {
        self.selection_rects_inner(range, Some(&visible_y))
    }

    fn selection_rects_inner(
        &self,
        range: Range<usize>,
        visible_y: Option<&Range<f64>>,
    ) -> Vec<Rect> {
        if range.is_empty() || self.0.source.get(range.clone()).is_none() {
            return Vec::new();
        }
        let first = self.paragraph_at_offset(range.start);
        let last = self.paragraph_at_offset(range.end - 1);
        let paragraphs = &self.0.paragraphs[first..=last];
        let paragraphs = if let Some(visible_y) = visible_y {
            let start = paragraphs.partition_point(|p| p.top + p.shape.height <= visible_y.start);
            let end = paragraphs
                .partition_point(|p| p.top < visible_y.end)
                .max(start);
            &paragraphs[start..end]
        } else {
            paragraphs
        };
        let mut result = Vec::new();
        for paragraph in paragraphs {
            let lines =
                visible_y.map_or(0..paragraph.shape.lines.len(), |y| paragraph.lines_for_y(y));
            let local = range.start.saturating_sub(paragraph.start)..range.end - paragraph.start;
            for index in lines {
                let line = &paragraph.shape.lines[index];
                if !overlaps(&line.range, &local) && local.start < line.range.end {
                    continue;
                }
                let mut segment = None;
                for fragment in &line.fragments {
                    if overlaps(&fragment.range, &local) {
                        let rect = fragment
                            .paint_rect(paragraph.top + line.top, paragraph.top + line.bottom);
                        if let Some(current) = segment
                            && let Some(joined) = join_rects(current, rect)
                        {
                            segment = Some(joined);
                        } else if let Some(previous) = segment.replace(rect) {
                            result.push(previous);
                        }
                    }
                }
                if let Some(rect) = segment {
                    result.push(rect);
                }
                if index + 1 == paragraph.shape.lines.len()
                    && range.end > paragraph.content_range().end
                    && let Some(rect) = paragraph.break_rect(self.0.style.font_size * 0.4)
                {
                    result.push(rect);
                }
            }
        }
        result
    }

    /// First connected rectangle and the portion of the range it covers.
    /// A collapsed range returns a caret rectangle.
    pub fn first_rect(&self, range: Range<usize>) -> Option<(Range<usize>, Rect)> {
        self.0.source.get(range.clone())?;
        if range.is_empty() {
            return self
                .caret_rect(Caret::new(range.start))
                .map(|rect| (range, rect));
        }
        let paragraph = &self.0.paragraphs[self.paragraph_at_offset(range.start)];
        let content_end = paragraph.content_range().end;
        if range.start >= content_end {
            let rect = paragraph.break_rect(self.0.style.font_size * 0.4)?;
            return Some((range.start..range.end.min(paragraph.break_end), rect));
        }
        let local_start = range.start - paragraph.start;
        let local_end = range.end.min(content_end) - paragraph.start;
        let line = &paragraph.shape.lines[paragraph.shape.line_at_offset(Caret::new(local_start))];
        let top = paragraph.top + line.top;
        let bottom = paragraph.top + line.bottom;
        let mut fragments = line
            .logical
            .iter()
            .map(|&index| &line.fragments[index])
            .skip_while(|fragment| fragment.range.end <= local_start);
        let first = fragments.next()?;
        let mut rect = first.paint_rect(top, bottom);
        let mut actual_end = first.range.end.min(local_end);
        for fragment in fragments.take_while(|fragment| fragment.range.start < local_end) {
            if fragment.range.start != actual_end {
                break;
            }
            let next = fragment.paint_rect(top, bottom);
            let Some(joined) = join_rects(rect, next) else {
                break;
            };
            actual_end = fragment.range.end.min(local_end);
            rect = joined;
        }
        Some((range.start..paragraph.start + actual_end, rect))
    }

    /// Individual text rectangles in logical order for synchronous native queries.
    pub fn visible_range_rects(&self, visible_y: Range<f64>) -> Vec<(Range<usize>, Rect)> {
        let mut result = Vec::new();
        for paragraph in self.paragraphs_for_y(&visible_y) {
            for index in paragraph.lines_for_y(&visible_y) {
                let line = &paragraph.shape.lines[index];
                let top = paragraph.top + line.top;
                let bottom = paragraph.top + line.bottom;
                for &index in &line.logical {
                    let fragment = &line.fragments[index];
                    let range = paragraph.start + fragment.range.start
                        ..paragraph.start + fragment.range.end;
                    result.push((range, fragment.paint_rect(top, bottom)));
                }
            }
            let end = paragraph.content_range().end;
            if let Some(rect) = paragraph.break_rect(self.0.style.font_size * 0.4)
                && rect.edges()[1] < visible_y.end
                && visible_y.start < rect.edges()[3]
            {
                result.push((end..paragraph.break_end, rect));
            }
        }
        result
    }
}

fn overlaps(left: &Range<usize>, right: &Range<usize>) -> bool {
    left.start < right.end && right.start < left.end
}

fn join_rects(a: Rect, b: Rect) -> Option<Rect> {
    let [ax0, ay0, ax1, ay1] = a.edges();
    let [bx0, by0, bx1, by1] = b.edges();
    (ay0 == by0 && ay1 == by1 && ax1 + 0.001 >= bx0 && bx1 + 0.001 >= ax0)
        .then(|| Rect::new(ax0.min(bx0), ay0, ax1.max(bx1), ay1))
}
