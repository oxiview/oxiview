//! Split gradients only at straight/arc boundaries so the color field never
//! projects from one side of a thin control onto the other side.

use super::{Brush, Color, ColorStop, Error, Primitive, Rect, Stop, StrokeStyle};
use crate::comet::{point_on_rounded_rect, rounded_rect_path};
use oxiview_base::BezierPath;
use std::f64::consts::FRAC_PI_2;

pub(super) struct Track {
    pub(super) rect: Rect,
    pub(super) radius: f64,
    pub(super) width: f64,
    pub(super) path: BezierPath,
    edges: [f64; 9],
}

/// A point shared by all inset contours. On a line the fraction locates the
/// point along that edge. On a turn it represents the fraction of a quarter arc.
#[derive(Clone, Copy)]
pub(super) struct Position {
    part: usize,
    fraction: f64,
}

impl Track {
    pub(super) fn new(bounds: Rect, radius: f64, width: f64) -> Result<Self, Error> {
        let [x, y, right, bottom] = bounds.edges();
        let width = width.min((right - x).min(bottom - y) * 0.45);
        let d = width / 2.;
        let rect = Rect::new(x + d, y + d, right - d, bottom - d);
        let radius = (radius - d).max(0.);
        let path = rounded_rect_path(rect, radius)?;
        let dx = (rect.size().width() - radius * 2.).max(0.);
        let dy = (rect.size().height() - radius * 2.).max(0.);
        let arc = radius * FRAC_PI_2;
        let mut edges = [0.; 9];
        for (i, length) in [dx, arc, dy, arc, dx, arc, dy, arc].into_iter().enumerate() {
            edges[i + 1] = edges[i] + length;
        }
        if !edges[8].is_finite() || edges[8] <= 0. {
            return Err(Error::InvalidGeometry);
        }
        Ok(Self {
            rect,
            radius,
            width,
            path,
            edges,
        })
    }

    pub(super) fn perimeter(&self) -> f64 {
        self.edges[8]
    }

    pub(super) fn position(&self, phase: f64) -> Position {
        let d = phase.rem_euclid(1.) * self.perimeter();
        for (part, &[a, b]) in self.edges.array_windows().enumerate() {
            if d < b {
                return Position {
                    part,
                    fraction: (d - a) / (b - a),
                };
            }
        }
        Position {
            part: 0,
            fraction: 0.,
        }
    }

    pub(super) fn emit(&self, out: &mut Vec<Primitive>, position: Position, stops: &[Stop]) {
        let Some(&(lo, _)) = stops.first() else {
            return;
        };
        let Some(&(hi, _)) = stops.last() else { return };
        let i = position.part;
        let center = self.edges[i] + (self.edges[i + 1] - self.edges[i]) * position.fraction;
        let length = self.perimeter();
        // Draw both sides of the origin without ever adding a cap at the seam.
        let offset = if center + lo < 0. { length } else { -length };
        for head in [center, center + offset] {
            if head + hi <= 0. || head + lo >= length {
                continue;
            }
            for &[a, b] in self.edges.array_windows() {
                let left = a.max(head + lo);
                let right = b.min(head + hi);
                if right - left < 0.001 {
                    continue;
                }
                let start = left / length;
                let end = right / length;
                let gradient = clipped_stops(stops, left - head, right - head);
                out.push(Primitive::StrokePath(
                    self.path.clone(),
                    StrokeStyle::new(self.width).with_trim(start, end),
                    Brush::LinearGradient(
                        point_on_rounded_rect(self.rect, self.radius, start),
                        point_on_rounded_rect(self.rect, self.radius, end),
                        gradient,
                    ),
                ));
            }
        }
    }
}

fn clipped_stops(stops: &[Stop], from: f64, to: f64) -> Vec<ColorStop> {
    let mut colors = Vec::with_capacity(stops.len() + 2);
    colors.push(ColorStop {
        position: 0.,
        color: sample(stops, from),
    });
    for &(d, color) in stops {
        let position = (d - from) / (to - from);
        if (1e-6..1. - 1e-6).contains(&position) {
            colors.push(ColorStop { position, color });
        }
    }
    colors.push(ColorStop {
        position: 1.,
        color: sample(stops, to),
    });
    colors
}

fn sample(stops: &[Stop], d: f64) -> Color {
    for &[(a, start), (b, end)] in stops.array_windows() {
        if d <= b && b > a {
            let t = ((d - a) / (b - a)).clamp(0., 1.) as f32;
            let ca = start.to_srgb();
            let cb = end.to_srgb();
            return Color::from_srgb(std::array::from_fn(|i| ca[i] + (cb[i] - ca[i]) * t));
        }
    }
    stops
        .last()
        .map_or_else(|| Color::from_rgba8(0, 0, 0, 0), |s| s.1)
}
