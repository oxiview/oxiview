//! Resolves a stroke's visible interval independently in each path-local contour.

mod curve;

use crate::{BezierPath, Error, PathCommand, StrokeStyle};
use curve::Curve;
use oxiview_base::Point;
use std::borrow::Cow;

impl StrokeStyle {
    /// Returns the centerline to stroke before applying the dash pattern, in local logical points.
    /// The full range borrows the original commands, including close commands. Partial contours
    /// keep their Bézier segments and are open so that both cut ends receive the stroke cap.
    ///
    /// # Errors
    /// Returns [`Error::InvalidStrokeTrim`] for invalid fractions and [`Error::InvalidPathLength`]
    /// if a contour's arc length cannot be represented when measuring a partial range.
    pub fn trimmed_commands<'a>(
        &self,
        path: &'a BezierPath,
    ) -> Result<Cow<'a, [PathCommand]>, Error> {
        self.validate_trim()?;
        if self.trim_start == 0.0 && self.trim_end == 1.0 {
            return Ok(Cow::Borrowed(path.commands()));
        }
        let span = self.trim_end - self.trim_start;
        if span == 0.0 {
            return Ok(Cow::Borrowed(&[]));
        }

        let mut output = Vec::new();
        let mut measured = Vec::new();
        let mut origin = Point::default();
        let mut current = origin;
        for &command in path.commands() {
            let curve = match command {
                PathCommand::MoveTo(start) => {
                    self.append_contour(&mut output, &measured)?;
                    measured.clear();
                    origin = start;
                    current = start;
                    continue;
                }
                PathCommand::LineTo(end) => Curve::Line(current, end),
                PathCommand::QuadTo(a, end) => Curve::Quad(current, a, end),
                PathCommand::CubicTo(a, b, end) => Curve::Cubic(current, a, b, end),
                PathCommand::Close => Curve::Line(current, origin),
            };
            current = curve.end();
            measured.push((curve, curve.length()));
        }
        self.append_contour(&mut output, &measured)?;
        Ok(Cow::Owned(output))
    }

    fn append_contour(
        &self,
        output: &mut Vec<PathCommand>,
        measured: &[(Curve, f64)],
    ) -> Result<(), Error> {
        let total: f64 = measured.iter().map(|(_, length)| length).sum();
        if !total.is_finite() {
            return Err(Error::InvalidPathLength);
        }
        let span = self.trim_end - self.trim_start;
        let offset = if self.trim_offset == 0.0 {
            0.0
        } else {
            self.trim_offset.rem_euclid(1.0)
        };
        let s0 = (self.trim_start + offset).rem_euclid(1.0);
        let s1 = s0 + span;
        if s1 <= 1.0 {
            append_slice(output, measured, s0 * total, s1 * total, false);
        } else {
            let before = output.len();
            append_slice(output, measured, s0 * total, total, false);
            let joined = output.len() > before
                && measured
                    .first()
                    .zip(measured.last())
                    .is_some_and(|((first, _), (last, _))| first.start() == last.end());
            append_slice(output, measured, 0.0, (s1 - 1.0) * total, joined);
        }
        Ok(())
    }
}

fn append_slice(
    output: &mut Vec<PathCommand>,
    measured: &[(Curve, f64)],
    start: f64,
    end: f64,
    continue_subpath: bool,
) {
    if start >= end {
        return;
    }
    let mut position = 0.0;
    let contour_start = output.len();
    for &(curve, length) in measured {
        if position >= end {
            break;
        }
        let next = position + length;
        if next > start && next > position {
            let from = (start - position).max(0.0);
            // Keep shared vertices exact when cumulative length addition rounds up or down.
            let to = if end >= next {
                length
            } else {
                (end - position).min(length)
            };
            if from < to {
                let visible = curve.slice_by_length(from, to, length);
                if output.len() == contour_start && !continue_subpath {
                    output.push(PathCommand::MoveTo(visible.start()));
                }
                output.push(visible.command());
            }
        }
        position = next;
    }
}

#[cfg(test)]
mod tests;
