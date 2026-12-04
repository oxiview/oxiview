//! Shared directed paths, stroke styles and picking geometry.
use super::DagDirection;
use crate::canvas::Viewport2D;
use oxiview_base::{BezierPath, Color, PathCommand, Point, Size};
use oxiview_scene::{Brush, Primitive, StrokeStyle};

/// Shape of connections between directed ports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EdgeCurve {
    /// Cubic spline tangent to each port normal.
    #[default]
    Bezier,
    /// Axis-aligned segments joined by rounded elbows.
    Orthogonal,
}
fn mix(a: Point, b: Point, t: f64) -> Point {
    Point::new(a.x() * (1. - t) + b.x() * t, a.y() * (1. - t) + b.y() * t)
}
fn length(a: Point, b: Point) -> f64 {
    (b.x() - a.x()).hypot(b.y() - a.y())
}
fn toward(a: Point, b: Point, r: f64) -> Point {
    let d = length(a, b);
    if d > 0. { mix(a, b, r / d) } else { a }
}
fn commands(start: Point, end: Point, curve: EdgeCurve, axis: DagDirection) -> Vec<PathCommand> {
    use PathCommand::{CubicTo, LineTo, MoveTo, QuadTo};
    let (x, y) = axis.axes(start);
    let (u, v) = axis.axes(end);
    let tangent = ((u - x).abs() * 0.5).max(12.);
    if curve == EdgeCurve::Bezier {
        return vec![
            MoveTo(start),
            CubicTo(axis.point(x + tangent, y), axis.point(u - tangent, v), end),
        ];
    }
    let mut corners = vec![start];
    if u >= x {
        let mid = x * 0.5 + u * 0.5;
        corners.extend([axis.point(mid, y), axis.point(mid, v)]);
    } else {
        let mid = if y == v { y + 20. } else { y * 0.5 + v * 0.5 };
        corners.extend([
            axis.point(x + 16., y),
            axis.point(x + 16., mid),
            axis.point(u - 16., mid),
            axis.point(u - 16., v),
        ]);
    }
    corners.push(end);
    corners.dedup();
    let mut out = vec![MoveTo(start)];
    for t in corners.windows(3) {
        let r = 6_f64
            .min(length(t[1], t[0]) * 0.5)
            .min(length(t[1], t[2]) * 0.5);
        out.push(LineTo(toward(t[1], t[0], r)));
        out.push(QuadTo(t[1], toward(t[1], t[2], r)));
    }
    out.push(LineTo(end));
    out
}
/// Builds a world-space edge path along either flow axis.
pub fn edge_path(
    start: Point,
    end: Point,
    curve: EdgeCurve,
    axis: DagDirection,
) -> Option<BezierPath> {
    BezierPath::new(commands(start, end, curve, axis)).ok()
}
fn distance(p: Point, a: Point, b: Point) -> f64 {
    let d = length(a, b);
    if d == 0. {
        return length(p, a);
    }
    let t = ((p.x() - a.x()) * ((b.x() - a.x()) / d) + (p.y() - a.y()) * ((b.y() - a.y()) / d)) / d;
    if !t.is_finite() {
        return f64::INFINITY;
    }
    length(p, mix(a, b, t.clamp(0., 1.)))
}
// Subdivide only hulls intersecting the pick aperture; the chord approximation
// converges to a fraction of the caller's tolerance, independent of edge length.
fn near_cubic(p: Point, points: [Point; 4], r: f64) -> bool {
    let mut stack = vec![(points, 0)];
    while let Some(([a, b, c, d], depth)) = stack.pop() {
        let hull = [a, b, c, d];
        if hull.iter().all(|q| q.x() < p.x() - r)
            || hull.iter().all(|q| q.x() > p.x() + r)
            || hull.iter().all(|q| q.y() < p.y() - r)
            || hull.iter().all(|q| q.y() > p.y() + r)
        {
            continue;
        }
        if depth == 20 || distance(b, a, d).max(distance(c, a, d)) <= (r * 0.04).max(1e-7) {
            if distance(p, a, d) <= r {
                return true;
            }
            continue;
        }
        let ab = mix(a, b, 0.5);
        let bc = mix(b, c, 0.5);
        let cd = mix(c, d, 0.5);
        let e = mix(ab, bc, 0.5);
        let f = mix(bc, cd, 0.5);
        let m = mix(e, f, 0.5);
        stack.extend([([a, ab, e, m], depth + 1), ([m, f, cd, d], depth + 1)]);
    }
    false
}
/// Tests a horizontal-port edge using a world-space pick radius.
pub fn hit_test_edge(
    point_world: Point,
    start: Point,
    end: Point,
    curve: EdgeCurve,
    tolerance: f64,
) -> bool {
    if ![
        point_world.x(),
        point_world.y(),
        start.x(),
        start.y(),
        end.x(),
        end.y(),
        tolerance,
    ]
    .iter()
    .all(|v| v.is_finite())
        || tolerance < 0.
    {
        return false;
    }
    let mut last = start;
    for cmd in commands(start, end, curve, DagDirection::LeftToRight) {
        let (p, hit) = match cmd {
            PathCommand::LineTo(p) => (p, distance(point_world, last, p) <= tolerance),
            PathCommand::QuadTo(b, p) => (
                p,
                near_cubic(
                    point_world,
                    [last, mix(last, b, 2. / 3.), mix(p, b, 2. / 3.), p],
                    tolerance,
                ),
            ),
            PathCommand::CubicTo(b, c, p) => {
                (p, near_cubic(point_world, [last, b, c, p], tolerance))
            }
            _ => continue,
        };
        if hit {
            return true;
        }
        last = p;
    }
    false
}
pub(super) struct Stroke {
    pub ink: Color,
    pub width: f64,
    pub dashed: bool,
    pub curve: EdgeCurve,
    pub axis: DagDirection,
}
impl Stroke {
    pub(super) fn paint(
        &self,
        start: Point,
        end: Point,
        camera: Viewport2D,
        viewport: Size,
        out: &mut Vec<Primitive>,
    ) {
        use PathCommand::{Close, CubicTo, LineTo, MoveTo, QuadTo};
        let z = camera.zoom();
        let width = (self.width * z).max(0.75);
        let arrow_len = (7. * z).max(3.5);
        let arrow_half = (3.5 * z).max(1.75);
        let map = |p| camera.world_to_view(p);
        let cmds: Vec<PathCommand> = commands(start, end, self.curve, self.axis)
            .into_iter()
            .map(|cmd| match cmd {
                MoveTo(a) => MoveTo(map(a)),
                LineTo(a) => LineTo(map(a)),
                QuadTo(a, b) => QuadTo(map(a), map(b)),
                CubicTo(a, b, c) => CubicTo(map(a), map(b), map(c)),
                Close => Close,
            })
            .collect();
        if !hull_intersects(&cmds, viewport, width.max(arrow_len) + 2.) {
            return;
        }
        if let Ok(path) = BezierPath::new(cmds) {
            let mut style = StrokeStyle::round(width);
            if self.dashed {
                let dash_scale = z.max(0.5);
                style = style.dashed(6. * dash_scale, 4. * dash_scale);
            }
            out.push(Primitive::StrokePath(path, style, Brush::Solid(self.ink)));
        }
        let tip = map(end);
        let (x, y) = self.axis.axes(tip);
        if let Ok(arrow) = BezierPath::new(vec![
            MoveTo(tip),
            LineTo(self.axis.point(x - arrow_len, y - arrow_half)),
            LineTo(self.axis.point(x - arrow_len, y + arrow_half)),
            Close,
        ]) {
            out.push(Primitive::FillPath(
                arrow,
                Default::default(),
                Brush::Solid(self.ink),
            ));
        }
    }
}

fn hull_intersects(cmds: &[PathCommand], viewport: Size, margin: f64) -> bool {
    if !(viewport.width() > 0. && viewport.height() > 0.) {
        return true;
    }
    let (mut min_x, mut min_y) = (f64::INFINITY, f64::INFINITY);
    let (mut max_x, mut max_y) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut visit = |p: Point| {
        min_x = min_x.min(p.x());
        min_y = min_y.min(p.y());
        max_x = max_x.max(p.x());
        max_y = max_y.max(p.y());
    };
    for &cmd in cmds {
        match cmd {
            PathCommand::MoveTo(a) | PathCommand::LineTo(a) => visit(a),
            PathCommand::QuadTo(a, b) => {
                visit(a);
                visit(b);
            }
            PathCommand::CubicTo(a, b, c) => {
                visit(a);
                visit(b);
                visit(c);
            }
            PathCommand::Close => {}
        }
    }
    max_x + margin >= 0.
        && min_x - margin <= viewport.width()
        && max_y + margin >= 0.
        && min_y - margin <= viewport.height()
}
