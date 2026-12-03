//! Shape-preserving piecewise Hermite strokes and closed area fills.

use super::{CurveInterpolation, plot};
use oxiview_base::{Color, PathCommand, Point};
use oxiview_reactive::ReactiveError;
use oxiview_scene::{Brush, Primitive, StrokeStyle};

#[derive(Clone, Copy)]
pub(super) struct Curve {
    pub interpolation: CurveInterpolation,
    pub stroke: StrokeStyle,
    pub ink: Color,
    pub area: Option<Color>,
}
impl Curve {
    pub(super) fn draw(
        self,
        out: &mut Vec<Primitive>,
        points: &[Point],
        baseline: f64,
    ) -> Result<(), ReactiveError> {
        let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
            return Ok(());
        };
        if points.len() == 1 {
            out.push(plot::dot(first, self.stroke.width.max(1.), self.ink));
            return Ok(());
        }
        let mut commands = vec![PathCommand::MoveTo(first)];
        for (i, pair) in points.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            let dx = b.x() - a.x();
            if self.interpolation == CurveInterpolation::Linear || dx <= 0. {
                commands.push(PathCommand::LineTo(b));
                continue;
            }
            let slope = (b.y() - a.y()) / dx;
            let left = i
                .checked_sub(1)
                .map_or(slope, |j| tangent(points[j], a, slope));
            let right = points.get(i + 2).map_or(slope, |&c| tangent(b, c, slope));
            commands.push(PathCommand::CubicTo(
                Point::new(a.x() + dx / 3., a.y() + left * dx / 3.),
                Point::new(b.x() - dx / 3., b.y() - right * dx / 3.),
                b,
            ));
        }
        let line = plot::path(commands.clone())?;
        if let Some(color) = self.area {
            commands.extend([
                PathCommand::LineTo(Point::new(last.x(), baseline)),
                PathCommand::LineTo(Point::new(first.x(), baseline)),
                PathCommand::Close,
            ]);
            out.push(Primitive::FillPath(
                plot::path(commands)?,
                Default::default(),
                Brush::Solid(color),
            ));
        }
        out.push(plot::stroke(line, self.stroke, self.ink));
        Ok(())
    }
}
// Minmod limits each endpoint slope to both adjacent secants.
fn tangent(a: Point, b: Point, slope: f64) -> f64 {
    let dx = b.x() - a.x();
    if dx <= 0. {
        return 0.;
    }
    let neighbor = (b.y() - a.y()) / dx;
    if neighbor.signum() == slope.signum() {
        slope.signum() * slope.abs().min(neighbor.abs())
    } else {
        0.
    }
}
