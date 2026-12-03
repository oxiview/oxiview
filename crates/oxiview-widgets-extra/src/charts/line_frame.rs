//! Prepared visible samples, inspection lookup and bounded line geometry.

use super::{
    ChartSeries, CurveInterpolation, DataPoint, LinearScale, ReferenceLine, ReferenceTone,
    curve::Curve,
    decimate_lttb,
    plot::{self, Axes},
    scale::extent,
};
use crate::SeriesPalette;
use oxiview_base::{Rect, Size};
use oxiview_reactive::ReactiveError;
use oxiview_scene::{Primitive, StrokeStyle};
use oxiview_style::linear::LinearPalette;
use std::collections::BTreeSet;

struct Trace {
    name: String,
    points: Vec<DataPoint>,
    drawing: Vec<DataPoint>,
    slot: usize,
    width: f64,
    area: bool,
    dash: bool,
}
pub(super) struct Frame {
    traces: Vec<Trace>,
    x: (f64, f64),
    y: (f64, f64),
}
impl Frame {
    pub(super) fn new(
        series: &[ChartSeries],
        hidden: &BTreeSet<String>,
        zoom: Option<(f64, f64)>,
        bounds: Option<(f64, f64)>,
        budget: usize,
    ) -> Self {
        let zoom = zoom.filter(|(a, b)| a.is_finite() && b.is_finite() && a < b);
        let mut traces = Vec::new();
        for (index, s) in series
            .iter()
            .enumerate()
            .filter(|(_, s)| !hidden.contains(&s.id))
        {
            let points = visible_samples(&s.points, zoom);
            let drawing = decimate_lttb(&points, budget);
            traces.push(Trace {
                name: s.name.clone(),
                points,
                drawing,
                slot: s.slot.unwrap_or(index),
                width: s.width,
                area: s.area,
                dash: s.dash,
            });
        }
        let x = zoom
            .unwrap_or_else(|| extent(traces.iter().flat_map(|s| s.points.iter().map(|p| p.x))));
        let y = bounds
            .unwrap_or_else(|| extent(traces.iter().flat_map(|s| s.points.iter().map(|p| p.y))));
        Self { traces, x, y }
    }
    pub(super) fn axes(&self, size: Size) -> Axes {
        Axes::new(size, self.x, self.y)
    }
    pub(super) fn step(&self, current: Option<f64>, forward: bool) -> Option<f64> {
        let mut xs = self
            .traces
            .iter()
            .filter_map(|s| {
                if forward {
                    let i = current.map_or(0, |x| s.points.partition_point(|p| p.x <= x));
                    s.points.get(i)
                } else {
                    let i =
                        current.map_or(s.points.len(), |x| s.points.partition_point(|p| p.x < x));
                    i.checked_sub(1).and_then(|i| s.points.get(i))
                }
            })
            .map(|p| p.x);
        let next = if forward {
            xs.min_by(f64::total_cmp)
        } else {
            xs.by_ref().max_by(f64::total_cmp)
        };
        next.or(current)
    }
    pub(super) fn readout(&self, x: Option<f64>) -> String {
        let mut parts = Vec::new();
        if let Some(x) = x {
            parts.push(format!("X {x}"));
        }
        for s in &self.traces {
            let Some(last) = s.points.last() else {
                continue;
            };
            if let Some(x) = x {
                let i = s.points.partition_point(|p| p.x < x);
                let b = s.points.get(i).unwrap_or(last);
                let a = i.checked_sub(1).and_then(|i| s.points.get(i)).unwrap_or(b);
                let sample = if (a.x - x).abs() <= (b.x - x).abs() {
                    a
                } else {
                    b
                };
                parts.push(format!("{} {}", s.name, sample.y));
            } else {
                parts.push(format!(
                    "{}  min {}  max {}  latest {}",
                    s.name,
                    s.points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min),
                    s.points
                        .iter()
                        .map(|p| p.y)
                        .fold(f64::NEG_INFINITY, f64::max),
                    last.y
                ));
            }
        }
        if parts.is_empty() {
            "No samples".into()
        } else {
            parts.join("   ")
        }
    }
    pub(super) fn draw(
        &self,
        size: Size,
        p: LinearPalette,
        interpolation: CurveInterpolation,
        refs: &[ReferenceLine],
    ) -> Result<Vec<Primitive>, ReactiveError> {
        let axes = self.axes(size);
        let mut out = axes.grid(p);
        let colors = SeriesPalette::for_palette(p);
        for s in &self.traces {
            let points = s
                .drawing
                .iter()
                .map(|v| axes.point(v.x, v.y))
                .collect::<Vec<_>>();
            let stroke = StrokeStyle::round(s.width);
            let curve = Curve {
                interpolation,
                stroke: if s.dash {
                    stroke.dashed(6., 4.)
                } else {
                    stroke
                },
                ink: colors.color(s.slot),
                area: s.area.then(|| colors.fill_tint(s.slot, 0.18)),
            };
            curve.draw(&mut out, &points, axes.y.range().0)?;
        }
        for line in refs.iter().filter(|r| r.y.is_finite()) {
            let y = axes.y.project(line.y);
            let color = match line.tone {
                ReferenceTone::Accent => p.accent,
                ReferenceTone::Warning => p.warning_border,
                ReferenceTone::Error => p.error,
            };
            out.push(plot::fill(
                Rect::new(axes.x.range().0, y, axes.x.range().1, y + 1.),
                color,
            ));
        }
        Ok(out)
    }
}

// Include the intersections with both brush edges so a window between sparse
// samples still contains the segment crossing it.
fn visible_samples(input: &[DataPoint], zoom: Option<(f64, f64)>) -> Vec<DataPoint> {
    let mut points: Vec<_> = input.iter().copied().filter(|p| p.finite()).collect();
    if !points.is_sorted_by(|a, b| a.x <= b.x) {
        points.sort_by(|a, b| a.x.total_cmp(&b.x));
    }
    let Some((lo, hi)) = zoom else {
        return points;
    };
    let start = points.partition_point(|p| p.x < lo);
    let end = points.partition_point(|p| p.x <= hi);
    let boundary = |i: usize, x: f64| {
        let a = points.get(i.checked_sub(1)?)?;
        let b = points.get(i)?;
        if !(a.x < x && x < b.x) {
            return None;
        }
        let y = if a.y == b.y {
            a.y
        } else {
            LinearScale::new((a.x, b.x), (a.y, b.y)).project(x)
        };
        Some(DataPoint::new(x, y))
    };
    boundary(start, lo)
        .into_iter()
        .chain(points[start..end].iter().copied())
        .chain(boundary(end, hi))
        .collect()
}
