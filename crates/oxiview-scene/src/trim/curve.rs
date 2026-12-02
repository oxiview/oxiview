//! Measures a path segment in local logical points and splits its original Bézier geometry.

use oxiview_base::{PathCommand, Point};

#[derive(Clone, Copy)]
pub(super) enum Curve {
    Line(Point, Point),
    Quad(Point, Point, Point),
    Cubic(Point, Point, Point, Point),
}

impl Curve {
    pub(super) fn start(self) -> Point {
        match self {
            Self::Line(p, _) | Self::Quad(p, ..) | Self::Cubic(p, ..) => p,
        }
    }

    pub(super) fn end(self) -> Point {
        match self {
            Self::Line(_, p) | Self::Quad(_, _, p) | Self::Cubic(_, _, _, p) => p,
        }
    }

    pub(super) fn command(self) -> PathCommand {
        match self {
            Self::Line(_, p) => PathCommand::LineTo(p),
            Self::Quad(_, b, c) => PathCommand::QuadTo(b, c),
            Self::Cubic(_, b, c, d) => PathCommand::CubicTo(b, c, d),
        }
    }

    pub(super) fn length(self) -> f64 {
        if let Self::Line(a, b) = self {
            return (b.x() - a.x()).hypot(b.y() - a.y());
        }
        let speed = Speed::new(self);
        speed.length_to(1.0) * speed.scale
    }

    pub(super) fn slice_by_length(self, start: f64, end: f64, length: f64) -> Self {
        if start == 0.0 && end == length {
            return self;
        }
        if let Self::Line(a, b) = self {
            return Self::Line(lerp(a, b, start / length), lerp(a, b, end / length));
        }
        let speed = Speed::new(self);
        let t0 = speed.parameter_at(start, length);
        let t1 = speed.parameter_at(end, length);
        if t1 == 1.0 {
            return self.split(t0).1;
        }
        let prefix = self.split(t1).0;
        if t0 == 0.0 || t1 == 0.0 {
            return prefix;
        }
        prefix.split(t0.min(t1) / t1).1
    }

    fn split(self, t: f64) -> (Self, Self) {
        match self {
            Self::Line(a, b) => {
                let p = lerp(a, b, t);
                (Self::Line(a, p), Self::Line(p, b))
            }
            Self::Quad(a, b, c) => {
                let ab = lerp(a, b, t);
                let bc = lerp(b, c, t);
                let p = lerp(ab, bc, t);
                (Self::Quad(a, ab, p), Self::Quad(p, bc, c))
            }
            Self::Cubic(a, b, c, d) => {
                let ab = lerp(a, b, t);
                let bc = lerp(b, c, t);
                let cd = lerp(c, d, t);
                let abc = lerp(ab, bc, t);
                let bcd = lerp(bc, cd, t);
                let p = lerp(abc, bcd, t);
                (Self::Cubic(a, ab, abc, p), Self::Cubic(p, bcd, cd, d))
            }
        }
    }
}

fn lerp(a: Point, b: Point, t: f64) -> Point {
    fn component(a: f64, b: f64, t: f64) -> f64 {
        let delta = b - a;
        if !delta.is_finite() {
            (1.0 - t).mul_add(a, t * b)
        } else if t <= 0.5 {
            delta.mul_add(t, a)
        } else {
            (-delta).mul_add(1.0 - t, b)
        }
    }
    Point::new(component(a.x(), b.x(), t), component(a.y(), b.y(), t))
}

/// Quadratic Bézier representation of the derivative, including degree-elevated
/// linear derivatives. Normalization keeps instantaneous speeds representable even
/// when they exceed the finite range in local units and the integrated length fits.
struct Speed {
    controls: [Point; 3],
    scale: f64,
    turns: [f64; 4],
}

impl Speed {
    fn new(curve: Curve) -> Self {
        let (points, degree) = match curve {
            Curve::Line(a, b) => ([a, b, a, b], 1.0),
            Curve::Quad(a, b, c) => ([a, b, b, c], 2.0),
            Curve::Cubic(a, b, c, d) => ([a, b, c, d], 3.0),
        };
        let extent = points
            .array_windows()
            .map(|[a, b]| (b.x() - a.x()).abs().max((b.y() - a.y()).abs()))
            .fold(0.0, f64::max);
        let scale = if extent == 0.0 {
            1.0
        } else {
            extent.min(f64::MAX)
        };
        let delta = |a: f64, b: f64| {
            let d = b - a;
            degree
                * if d.is_finite() {
                    d / scale
                } else {
                    b / scale - a / scale
                }
        };
        let edge = |a: Point, b: Point| Point::new(delta(a.x(), b.x()), delta(a.y(), b.y()));
        let [a, b, c, d] = points;
        let first = edge(a, b);
        let last = edge(c, d);
        let middle = match curve {
            Curve::Cubic(..) => edge(b, c),
            _ => lerp(first, last, 0.5),
        };
        let [x1, x2] = axis_turns(first.x(), middle.x(), last.x());
        let [y1, y2] = axis_turns(first.y(), middle.y(), last.y());
        let mut turns = [x1, x2, y1, y2];
        turns.sort_unstable_by(f64::total_cmp);
        Self {
            controls: [first, middle, last],
            scale,
            turns,
        }
    }

    fn at(&self, t: f64) -> f64 {
        let [a, b, c] = self.controls;
        let u = 1.0 - t;
        let component = |a, b, c| (u * u) * a + (2.0 * u * t) * b + (t * t) * c;
        let x: f64 = component(a.x(), b.x(), c.x());
        x.hypot(component(a.y(), b.y(), c.y()))
    }

    fn length_to(&self, t: f64) -> f64 {
        // A short reversal between quadrature samples can otherwise look exactly straight.
        let mut sum = 0.0;
        let mut start = 0.0;
        for turn in self.turns.into_iter().chain([1.0]) {
            let end = turn.min(t);
            if end > start {
                let whole = self.gauss(start, end);
                sum += self.refine(start, end, whole, whole * 1e-11, 20);
                start = end;
            }
            if end == t {
                break;
            }
        }
        sum
    }

    fn refine(&self, a: f64, b: f64, whole: f64, tolerance: f64, depth: u8) -> f64 {
        let m = a.midpoint(b);
        if m == a || m == b {
            return whole;
        }
        let left = self.gauss(a, m);
        let right = self.gauss(m, b);
        let sum = left + right;
        if depth == 0 || (sum - whole).abs() <= tolerance {
            return sum;
        }
        self.refine(a, m, left, tolerance * 0.5, depth - 1)
            + self.refine(m, b, right, tolerance * 0.5, depth - 1)
    }

    /// Five-point Gauss–Legendre quadrature on a parameter interval.
    fn gauss(&self, a: f64, b: f64) -> f64 {
        let m = a.midpoint(b);
        let h = 0.5 * (b - a);
        let pair = |node| self.at(m - h * node) + self.at(m + h * node);
        (b - a)
            * (0.284_444_444_444_444_44 * self.at(m)
                + 0.239_314_335_249_683_24 * pair(0.538_469_310_105_683_1)
                + 0.118_463_442_528_094_55 * pair(0.906_179_845_938_664))
    }

    fn parameter_at(&self, distance: f64, length: f64) -> f64 {
        if distance == 0.0 {
            return 0.0;
        }
        if distance >= length {
            return 1.0;
        }
        let target = distance / self.scale;
        let (mut lo, mut hi) = (0.0, 1.0);
        let mut t = self.initial_parameter(target);
        for _ in 0..52 {
            let error = self.length_to(t) - target;
            if error.abs() <= target * 1e-11 {
                break;
            }
            if error > 0.0 {
                hi = t;
            } else {
                lo = t;
            }
            // At stationary points the Newton step can leave the bracket.
            let next = t - error / self.at(t);
            t = if next > lo && next < hi {
                next
            } else {
                lo.midpoint(hi)
            };
        }
        t
    }

    fn initial_parameter(&self, target: f64) -> f64 {
        // Integrate the magnitudes of the three power-basis derivative terms.
        // The dominant term gives the right scale even at a stationary endpoint.
        let [a, b, c] = self.controls;
        let linear = a.x().hypot(a.y());
        let quadratic = (b.x() - a.x()).hypot(b.y() - a.y());
        let cubic = (a.x() - 2.0 * b.x() + c.x()).hypot(a.y() - 2.0 * b.y() + c.y()) / 3.0;
        (target / linear)
            .min((target / quadratic).sqrt())
            .min((target / cubic).cbrt())
            .min(1.0)
    }
}

/// Parameter roots of a quadratic velocity component inside the segment. An unused
/// slot ends at one so every integration interval stays within the segment.
fn axis_turns(a: f64, b: f64, c: f64) -> [f64; 2] {
    if (a >= 0.0 && b >= 0.0 && c >= 0.0) || (a <= 0.0 && b <= 0.0 && c <= 0.0) {
        return [1.0; 2];
    }
    let linear = 2.0 * (b - a);
    let quadratic = a - 2.0 * b + c;
    let roots = if quadratic == 0.0 {
        [-a / linear, 1.0]
    } else {
        let discriminant = linear.mul_add(linear, -4.0 * quadratic * a);
        if discriminant < 0.0 {
            return [1.0; 2];
        }
        let q = -0.5 * (linear + discriminant.sqrt().copysign(linear));
        [q / quadratic, a / q]
    };
    roots.map(|t| if t > 0.0 && t < 1.0 { t } else { 1.0 })
}
