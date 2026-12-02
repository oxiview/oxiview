//! Reserves both edges of each visual span fragment while preserving native soft-wrap opportunities.

use crate::TextBrush;
use parley::{Layout, Line, PositionedLayoutItem, layout::BreakReason};

/// Tracks contiguous visual fragments across shaping and fallback-font runs.
#[derive(Clone, Copy, Default, PartialEq)]
struct Edge {
    span: u16,
    padding: f32,
}

impl Edge {
    fn of(item: &PositionedLayoutItem<'_, TextBrush>) -> Self {
        match item {
            PositionedLayoutItem::GlyphRun(run) => {
                let brush = run.style().brush;
                Self {
                    span: brush.span,
                    padding: brush.padding,
                }
            }
            PositionedLayoutItem::InlineBox(_) => Self::default(),
        }
    }
}

/// Distributes the line's reserved width onto the visual boundaries it came from.
pub(super) fn items<'a>(
    line: Line<'a, TextBrush>,
) -> impl Iterator<Item = (PositionedLayoutItem<'a, TextBrush>, f64)> {
    let mut shift = shifts(line);
    line.items().map(move |item| {
        let offset = shift(Edge::of(&item));
        (item, offset)
    })
}

/// Matches the glyph draw offset for clusters used in hit tests and selection geometry.
pub(super) fn cluster_shifts(line: Line<'_, TextBrush>) -> impl FnMut(Option<TextBrush>) -> f64 {
    let mut shift = shifts(line);
    move |brush| {
        shift(brush.map_or_else(Edge::default, |brush| Edge {
            span: brush.span,
            padding: brush.padding,
        }))
    }
}

fn shifts(line: Line<'_, TextBrush>) -> impl FnMut(Edge) -> f64 {
    let mut previous = Edge::default();
    let reserved = f64::from(line.metrics().inline_min_coord);
    let mut shift = -reserved;
    move |edge| {
        if reserved == 0.0 {
            return 0.0;
        }
        if previous != edge {
            shift += f64::from(previous.padding) + f64::from(edge.padding);
        }
        previous = edge;
        shift
    }
}

#[derive(Clone, Copy, Default)]
struct Segment {
    chars: u32,
    advance: f32,
    hanging: f32,
    padding: f32,
    first: Edge,
    last: Edge,
    end: BreakReason,
}

impl Segment {
    fn measure(line: Line<'_, TextBrush>, text: &str) -> Self {
        let mut segment = Self {
            chars: text[line.text_range()].chars().count() as u32,
            advance: line.metrics().advance,
            hanging: line.metrics().hanging_advance,
            end: line.break_reason(),
            ..Self::default()
        };
        let mut edges = line.items().map(|item| Edge::of(&item));
        if let Some(first) = edges.next() {
            segment.first = first;
            segment.last = first;
            segment.padding = first.padding * 2.0;
            for edge in edges {
                if edge != segment.last {
                    segment.padding += edge.padding * 2.0;
                    segment.last = edge;
                }
            }
        }
        // Concatenation compares source-adjacent edges even for right-to-left lines.
        if line.runs().next().is_some_and(|run| run.is_rtl()) {
            std::mem::swap(&mut segment.first, &mut segment.last);
        }
        segment
    }

    fn width(self) -> f32 {
        self.advance - self.hanging + self.padding
    }

    fn append(self, next: Self) -> Self {
        let shared = if self.last == next.first {
            self.last.padding * 2.0
        } else {
            0.0
        };
        Self {
            chars: self.chars + next.chars,
            advance: self.advance + next.advance,
            hanging: next.hanging,
            padding: self.padding + next.padding - shared,
            first: self.first,
            last: next.last,
            end: next.end,
        }
    }
}

pub(super) fn break_lines(
    layout: &mut Layout<TextBrush>,
    text: &str,
    width: Option<f64>,
    limit: Option<usize>,
) {
    // At zero width the native breaker exposes its indivisible words, inline objects and
    // hanging whitespace. Merge these opportunities while charging padding on both edges.
    layout.break_all_lines(width.map(|_| 0.0));
    let max = width.map_or(f32::MAX, |value| value as f32);
    let segments: Vec<_> = layout
        .lines()
        .map(|line| Segment::measure(line, text))
        .collect();
    let mut units = wrap_units(&segments, max);
    let limit = width.and(limit).unwrap_or(usize::MAX);
    loop {
        let mut rows = pack_rows(&units, max, limit);
        place_rows(layout, &rows, max);
        let mut split = false;
        let mut realign = false;
        for (line, row) in layout.lines().zip(&mut rows) {
            let visual = Segment::measure(line, text);
            // Reordering mixed bidi levels can divide a logical span into extra visual
            // fragments. Retry at a native wrap opportunity whenever those edges overflow.
            if row.start < row.last && visual.width() > max {
                units[row.last].break_before = true;
                split = true;
            }
            if visual.padding != row.content.padding {
                row.content.padding = visual.padding;
                realign = true;
            }
        }
        // Every retry permanently separates at least one previously joined pair. A single
        // indivisible unit may overflow just as an ordinary unbreakable word can.
        if !split {
            if realign {
                place_rows(layout, &rows, max);
            }
            return;
        }
    }
}

struct Unit {
    segment: Segment,
    break_before: bool,
}

struct Row {
    content: Segment,
    start: usize,
    last: usize,
}

fn wrap_units(segments: &[Segment], max: f32) -> Vec<Unit> {
    let mut units = Vec::new();
    // Emergency breaks are only available within a word that cannot fit on its own.
    for pieces in segments.split_inclusive(|piece| piece.end != BreakReason::Emergency) {
        let Some(word) = pieces.iter().copied().reduce(Segment::append) else {
            continue;
        };
        if pieces.len() > 1 && word.width() > max {
            units.extend(pieces.iter().enumerate().map(|(index, &segment)| Unit {
                segment,
                break_before: index == 0,
            }));
        } else {
            units.push(Unit {
                segment: word,
                break_before: false,
            });
        }
    }
    units
}

fn pack_rows(units: &[Unit], width: f32, limit: usize) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for (index, unit) in units.iter().enumerate() {
        if let Some(last) = rows.last_mut()
            && !unit.break_before
            && last.content.end != BreakReason::Explicit
            && unit.segment.chars != 0
        {
            let merged = last.content.append(unit.segment);
            if merged.width() <= width {
                last.content = merged;
                last.last = index;
                continue;
            }
        }
        if rows.len() >= limit {
            break;
        }
        rows.push(Row {
            content: unit.segment,
            start: index,
            last: index,
        });
    }
    rows
}

fn place_rows(layout: &mut Layout<TextBrush>, rows: &[Row], max: f32) {
    let mut breaker = layout.break_lines();
    breaker.state_mut().set_layout_max_advance(max);
    for row in rows {
        let row = row.content;
        // Placing all reserved space at the leading edge lets the native breaker measure
        // and align the complete line. Drawing redistributes it between visual fragments.
        breaker.state_mut().set_line_x(row.padding);
        breaker
            .state_mut()
            .set_line_max_advance((max - row.padding).max(0.0));
        if row.end == BreakReason::Explicit || row.chars == 0 {
            // Force this planned mandatory break even if reordered edges have changed its
            // measured advance. The native breaker retains a terminal newline's blank line.
            breaker.state_mut().set_layout_max_advance(f32::MAX);
            breaker.state_mut().set_line_max_advance(f32::MAX);
            breaker.break_next();
            breaker.set_prior_line_width((max - row.padding).max(0.0));
            breaker.state_mut().set_layout_max_advance(max);
        } else {
            breaker.break_next_with_length(row.chars);
        }
    }
    breaker.finish();
}
