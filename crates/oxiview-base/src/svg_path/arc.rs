//! Converts SVG endpoint arcs to tangent-matched cubic segments using the F.6 ellipse equations.

use crate::{Error, PathCommand, Point};
use std::f64::consts::{FRAC_PI_2, TAU};

pub(super) struct ArcSpec {
    pub(super) rx: f64,
    pub(super) ry: f64,
    pub(super) rotation: f64,
    pub(super) large: bool,
    pub(super) sweep: bool,
}

impl ArcSpec {
    pub(super) fn append(
        self,
        start: Point,
        end: Point,
        commands: &mut Vec<PathCommand>,
    ) -> Result<(), Error> {
        if start == end {
            return Ok(());
        }
        if self.rx == 0.0 || self.ry == 0.0 {
            commands.push(PathCommand::LineTo(end));
            return Ok(());
        }

        let (sin, cos) = (self.rotation % 360.0).to_radians().sin_cos();
        let mut ellipse = Ellipse {
            rx: self.rx.abs(),
            ry: self.ry.abs(),
            sin,
            cos,
        };
        let (u, v, length) = ellipse.normalized_chord(start, end)?;
        if length == 0.0 && !self.large {
            // A sweep below the smallest f64 has no representable sagitta, even at maximum radius.
            let dx = (end.x() - start.x()) / 3.0;
            let dy = (end.y() - start.y()) / 3.0;
            commands.push(PathCommand::CubicTo(
                Point::new(start.x() + dx, start.y() + dy),
                Point::new(end.x() - dx, end.y() - dy),
                end,
            ));
            return Ok(());
        }

        // In unit-circle space the center lies on the perpendicular bisector of the chord.
        let side = if self.large == self.sweep { -1.0 } else { 1.0 };
        let height = side * ((1.0 - length) * (1.0 + length)).sqrt();
        let cx = height * v;
        let cy = -height * u;
        let midpoint = Point::new(start.x().midpoint(end.x()), start.y().midpoint(end.y()));
        let center = ellipse.offset(midpoint, cx, cy);
        let minor_angle = 2.0 * length.asin();
        let angle = if self.large {
            TAU - minor_angle
        } else {
            minor_angle
        };
        let angle = if self.sweep { angle } else { -angle };
        ellipse.append_segments(
            commands,
            (start, end),
            center,
            (length * u - cx, length * v - cy),
            angle,
        )
    }
}

struct Ellipse {
    rx: f64,
    ry: f64,
    sin: f64,
    cos: f64,
}

impl Ellipse {
    fn unrotate(&self, dx: f64, dy: f64) -> (f64, f64) {
        (
            self.cos.mul_add(dx, self.sin * dy),
            self.cos.mul_add(dy, -self.sin * dx),
        )
    }

    // Returns the direction of the half-chord on the unit circle and its normalized length.
    fn normalized_chord(&mut self, start: Point, end: Point) -> Result<(f64, f64, f64), Error> {
        let (x, y) = self.unrotate(start.x().midpoint(-end.x()), start.y().midpoint(-end.y()));
        let u = x / self.rx;
        let v = y / self.ry;
        let length = u.hypot(v);
        if length > 1.0 {
            // F.6.6 preserves eccentricity when the requested ellipse cannot span the endpoints.
            if length.is_finite() {
                self.rx *= length;
                self.ry *= length;
            } else {
                // Tiny radii can need a scale larger than f64 even when the corrected radii fit.
                // Even the axis ratio can overflow. Its fourth root fits for any positive radii.
                let factor = self.rx.sqrt().sqrt() / self.ry.sqrt().sqrt();
                self.rx = x.hypot(y * factor * factor * factor * factor);
                self.ry = y.hypot(x / factor / factor / factor / factor);
            }
            if self.rx.is_finite() && self.ry.is_finite() {
                return Ok((x / self.rx, y / self.ry, 1.0));
            }
        } else if length >= f64::MIN_POSITIVE {
            return Ok((u / length, v / length, length));
        } else if length.is_finite() {
            return self.tiny_chord(start, end);
        }
        Err(Error::InvalidPath)
    }

    fn tiny_chord(&self, start: Point, end: Point) -> Result<(f64, f64, f64), Error> {
        // Recover the direction even when dividing by the radii rounded both components to zero.
        // Three exact 2^512 boosts span the exponent gap from the smallest chord to the largest radius.
        let boost = 2.0_f64.powi(512);
        let mut dx = start.x() - end.x();
        let mut dy = start.y() - end.y();
        let mut scale = 1.0;
        for _ in 0..3 {
            dx *= boost;
            dy *= boost;
            scale /= boost;
            let (x, y) = self.unrotate(dx * 0.5, dy * 0.5);
            let (u, v) = (x / self.rx, y / self.ry);
            let length = u.hypot(v);
            if length.is_normal() {
                return Ok((u / length, v / length, length * scale));
            }
        }
        Err(Error::InvalidPath)
    }
    fn offset(&self, origin: Point, u: f64, v: f64) -> Point {
        let x = u * self.rx;
        let y = v * self.ry;
        Point::new(
            self.cos.mul_add(x, -self.sin * y) + origin.x(),
            self.sin.mul_add(x, self.cos * y) + origin.y(),
        )
    }

    fn append_segments(
        &self,
        commands: &mut Vec<PathCommand>,
        (mut from, end): (Point, Point),
        center: Point,
        (mut u, mut v): (f64, f64),
        angle: f64,
    ) -> Result<(), Error> {
        // Keep each segment within a quarter turn, allowing for roundoff at exact quarters.
        let count = ((angle.abs() / FRAC_PI_2 - 4.0 * f64::EPSILON).ceil() as u32).max(1);
        let step = angle / f64::from(count);
        let (sin, cos) = step.sin_cos();
        let tangent = (4.0 / 3.0) * (step * 0.25).tan();
        for index in 1..=count {
            let next_u = cos.mul_add(u, -sin * v);
            let next_v = sin.mul_add(u, cos * v);
            // Pin the last endpoint so trigonometric rounding cannot move a following segment.
            let to = if index == count {
                end
            } else {
                self.offset(center, next_u, next_v)
            };
            let first = self.offset(from, -v * tangent, u * tangent);
            let second = self.offset(to, next_v * tangent, -next_u * tangent);
            if ![first, second, to]
                .iter()
                .all(|p| p.x().is_finite() && p.y().is_finite())
            {
                return Err(Error::InvalidPath);
            }
            commands.push(PathCommand::CubicTo(first, second, to));
            (u, v, from) = (next_u, next_v, to);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
