//! Text selection uses the glyph layouts submitted for the visible viewport.
//! Document positions survive scrolling. A drag retains only traversed runs.
use super::{Box2, Ink, Paint};
use oxiview::{Point, text::TextLayout};
use std::{collections::BTreeMap, ops::Range, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Position(i64, i64);
type Stop = (Position, usize);
#[derive(Clone)]
struct Run {
    layout: Rc<TextLayout>,
    at: Point,
    clip: Box2,
    position: Position,
    fixed: bool,
}

impl Run {
    fn local(&self, x: f64, y: f64) -> Point {
        Point::new(x - self.at.x(), y - self.at.y())
    }

    fn distance(&self, x: f64, y: f64) -> Option<f64> {
        let b = self.clip.intersect(Box2::new(
            self.at.x(),
            self.at.y(),
            self.layout.size().width(),
            self.layout.size().height(),
        ));
        if !b.valid() {
            return None;
        }
        let dx = (x - x.clamp(b.x, b.x + b.w)).abs();
        let dy = (y - y.clamp(b.y, b.y + b.h)).abs();
        Some(dx + dy * 3.)
    }

    fn offsets(&self, x: f64, y: f64, clicks: u32) -> Range<usize> {
        let point = self.local(x, y);
        match clicks {
            2 => self.layout.word_range_at_point(point),
            3.. => self
                .layout
                .paragraph_range_at(self.layout.hit_test_point(point)),
            _ => {
                let offset = self.layout.hit_test_point(point);
                offset..offset
            }
        }
    }
}

struct Mark {
    start: Stop,
    end: Stop,
    origin: Range<usize>,
    clicks: u32,
    fixed: bool,
    runs: BTreeMap<Position, Run>,
}
impl Mark {
    fn range(&self, key: Position, length: usize) -> Range<usize> {
        let (a, b) = if self.start <= self.end {
            (self.start, self.end)
        } else {
            (self.end, self.start)
        };
        if key < a.0 || key > b.0 {
            return 0..0;
        }
        let start = if key == a.0 { a.1.min(length) } else { 0 };
        let end = if key == b.0 { b.1.min(length) } else { length };
        start..end
    }

    fn text(&self) -> String {
        let mut text = String::new();
        let mut last: Option<&Run> = None;
        for (&key, run) in &self.runs {
            let source = run.layout.source_text();
            let Some(piece) = source
                .get(self.range(key, source.len()))
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            if let Some(prev) = last {
                let dy = (prev.position.0 - key.0).unsigned_abs() as f64 / 64.;
                let gap = run.at.x() - prev.at.x() - prev.layout.size().width();
                if dy > prev.layout.size().height() * 0.6 {
                    text.push('\n');
                } else if gap > 1.
                    && !piece.starts_with(char::is_whitespace)
                    && !text.ends_with(char::is_whitespace)
                {
                    text.push(' ');
                }
            }
            text.push_str(piece);
            last = Some(run);
        }
        text
    }
}

#[derive(Default)]
pub(crate) struct Selection {
    runs: Vec<Run>,
    mark: Option<Mark>,
    code: bool,
    fixed: bool,
    width: f64,
}
impl Selection {
    pub(super) fn begin_frame(&mut self, w: f64) {
        if self.width != w {
            self.mark = None;
        }
        self.runs.clear();
        self.width = w;
        self.code = false;
        self.fixed = false;
    }

    pub(super) fn fixed_layer(&mut self) {
        self.fixed = true;
    }

    fn nearest(&self, x: f64, y: f64, strict: bool) -> Option<&Run> {
        let scope = self.mark.as_ref().map(|m| m.fixed);
        let mut best = None;
        let mut nearest = if strict { 2. } else { f64::INFINITY };
        for run in self.runs.iter().rev() {
            if !strict && scope != Some(run.fixed) {
                continue;
            }
            if let Some(distance) = run.distance(x, y)
                && distance < nearest
            {
                nearest = distance;
                best = Some(run);
                if nearest == 0. {
                    break;
                }
            }
        }
        best
    }

    pub(crate) fn contains(&self, x: f64, y: f64) -> bool {
        self.nearest(x, y, true).is_some()
    }

    pub(crate) fn select(&mut self, x: f64, y: f64, clicks: u32, extend: bool) -> bool {
        if !extend {
            self.mark = None;
        }
        let Some(run) = self.nearest(x, y, !extend) else {
            return false;
        };
        let position = run.position;
        let fixed = run.fixed;
        let clicks = self.mark.as_ref().map_or(clicks, |mark| mark.clicks);
        let span = run.offsets(x, y, clicks);
        if let Some(mark) = &mut self.mark {
            if (position, span.start) < (mark.start.0, mark.origin.start) {
                mark.start.1 = mark.origin.end;
                mark.end = (position, span.start);
            } else {
                mark.start.1 = mark.origin.start;
                mark.end = (position, span.end);
            }
        } else {
            self.mark = Some(Mark {
                start: (position, span.start),
                end: (position, span.end),
                origin: span,
                clicks,
                fixed,
                runs: BTreeMap::new(),
            });
        }
        if let Some(mark) = &mut self.mark {
            for item in &self.runs {
                if item.fixed == mark.fixed
                    && !mark
                        .range(item.position, item.layout.source_text().len())
                        .is_empty()
                {
                    mark.runs
                        .entry(item.position)
                        .or_insert_with(|| item.clone());
                }
            }
        }
        true
    }

    pub(crate) fn clear(&mut self) -> bool {
        self.mark.take().is_some()
    }

    pub(crate) fn text(&self) -> String {
        self.mark.as_ref().map_or_else(String::new, Mark::text)
    }

    // DOM editing offsets count UTF-16 units. Selection within the Rust tree
    // stays in original UTF-8 byte offsets, including for non-BMP graphemes.
    pub(crate) fn editor(&self, value: &str, x: f64, y: f64, clicks: u32) -> [u32; 2] {
        if value.is_empty() {
            return [0, 0];
        }
        let Some(run) = self
            .runs
            .iter()
            .rev()
            .filter(|r| r.layout.source_text() == value)
            .filter_map(|r| r.distance(x, y).map(|d| (d, r)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, r)| r)
        else {
            return [0, 0];
        };
        let span = run.offsets(x, y, clicks);
        [span.start, span.end]
            .map(|byte| value.get(..byte).unwrap_or_default().encode_utf16().count() as u32)
    }
}

impl Paint<'_> {
    pub(super) fn selectable(&mut self, layout: &Rc<TextLayout>, at: Point) {
        if self.selection.code || layout.source_text().is_empty() {
            return;
        }
        let clip = self.scope().1;
        let fixed = self.selection.fixed;
        let y = at.y() + if fixed { 0. } else { self.scroll };
        let position = Position((y * 64.).round() as i64, (at.x() * 64.).round() as i64);
        if let Some(mark) = &self.selection.mark
            && mark.fixed == fixed
        {
            let range = mark.range(position, layout.source_text().len());
            let ink = if self.light {
                Ink::from_rgba8(99, 83, 210, 83)
            } else {
                Ink::from_rgba8(150, 126, 255, 110)
            };
            for rect in layout.selection_rects(range) {
                let [x, y, right, bottom] = rect.edges();
                self.fill(
                    Box2::new(at.x() + x, at.y() + y, right - x, bottom - y),
                    0.,
                    ink,
                );
            }
        }
        self.selection.runs.push(Run {
            layout: Rc::clone(layout),
            at,
            clip,
            position,
            fixed,
        });
    }

    pub(super) fn code_selection(&mut self, source: &str, at: Point, size: f64, line: f64) {
        if let Some(layout) = self.layout(source, size, 400, 100_000., line, true, self.colors.ink)
        {
            self.selectable(&layout, at);
        }
        self.selection.code = true;
    }
    pub(super) fn end_code_selection(&mut self) {
        self.selection.code = false;
    }
}

#[cfg(test)]
mod tests;
