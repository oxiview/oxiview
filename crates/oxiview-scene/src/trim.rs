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
        if self.trim_start == 0.0 && self.trim_end == 1.0 {
            return Ok(Cow::Borrowed(path.commands()));
        }
        self.validate_trim()?;
        if self.trim_start == self.trim_end {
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
        let (start, end) = (self.trim_start * total, self.trim_end * total);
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
                    if output.len() == contour_start {
                        output.push(PathCommand::MoveTo(visible.start()));
                    }
                    output.push(visible.command());
                }
            }
            position = next;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
