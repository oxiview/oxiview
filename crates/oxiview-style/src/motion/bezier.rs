//! Inverts the monotone time coordinate of a cubic Bézier easing to sample progress and speed.

use super::{MotionError, in_range};

/// Validated, unitless timing control points for [`super::Easing::cubic_bezier`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CubicBezier([f64; 4]);

// Construction excludes NaN, so equality is reflexive.
impl Eq for CubicBezier {}

impl CubicBezier {
    pub(super) fn new(points: [f64; 4]) -> Result<Self, MotionError> {
        let [x1, _, x2, _] = points;
        if !points.into_iter().all(f64::is_finite)
            || !(0.0..=1.0).contains(&x1)
            || !(0.0..=1.0).contains(&x2)
        {
            return Err(MotionError::InvalidBezier);
        }
        let curve = Self(points);
        in_range(curve.slope_bound())?;
        Ok(curve)
    }

    pub(super) fn progress_bound(self) -> f64 {
        let [_, y1, _, y2] = self.0;
        y1.abs().max(y2.abs()).max(1.0)
    }

    pub(super) fn slope_bound(self) -> f64 {
        // The derivative is a convex combination of three control-point differences.
        // Leave room for the product rule used at a live splice.
        12.0 * self.progress_bound() / f64::EPSILON
    }

    fn start_slope(self) -> Option<f64> {
        let [x1, y1, x2, y2] = self.0;
        for (x, y) in [(x1, y1), (x2, y2)] {
            if x > 0.0 {
                let limit = self.slope_bound() * 0.5;
                return Some((y / x).clamp(-limit, limit));
            }
            if y != 0.0 {
                return None;
            }
        }
        Some(1.0)
    }

    pub(super) fn sample(self, u: f64, q: f64, live: bool) -> (f64, f64, f64) {
        let [x1, y1, x2, y2] = self.0;
        let (mut progress, mut rest, mut slope) = if x1 == y1 && x2 == y2 {
            (u, q, 1.0)
        } else if u <= q {
            let (y, slope) = self.sample_from_start(u);
            (y, 1.0 - y, slope)
        } else {
            let reversed = Self([1.0 - x2, 1.0 - y2, 1.0 - x1, 1.0 - y1]);
            let (y, slope) = reversed.sample_from_start(q);
            (1.0 - y, y, slope)
        };
        if live && self.start_slope() != Some(0.0) {
            // Fade in the new curve to preserve the incoming velocity. Subtracting
            // its initial tangent could reverse even a monotone, steep easing.
            let weight = u * (1.0 + q);
            slope = weight * slope + 2.0 * q * progress;
            rest += progress * q * q;
            progress *= weight;
        }
        (progress, rest, slope)
    }

    fn sample_from_start(self, time: f64) -> (f64, f64) {
        let [x1, y1, x2, y2] = self.0;
        if time == 0.0 {
            return (0.0, self.start_slope().unwrap_or(0.0));
        }
        // Newton converges quickly for ordinary curves. The bracket also handles
        // flat time tangents, including x1 = 1 and x2 = 0 at the midpoint.
        let (mut low, mut high) = (0.0, 1.0);
        let mut t = time;
        for _ in 0..64 {
            let error = coordinate(t, x1, x2) - time;
            if error.abs() <= 2.0 * f64::EPSILON * time {
                break;
            }
            if error < 0.0 {
                low = t;
            } else {
                high = t;
            }
            let next = t - error / derivative(t, x1, x2);
            t = if low < next && next < high {
                next
            } else {
                (low + high) * 0.5
            };
        }
        let dx = derivative(t, x1, x2);
        // At a vertical time tangent the instantaneous speed is undefined. Use
        // zero there so a retarget at exactly that timestamp carries finite speed.
        let slope = if dx > 0.0 {
            let limit = self.slope_bound() * 0.5;
            (derivative(t, y1, y2) / dx).clamp(-limit, limit)
        } else {
            0.0
        };
        (coordinate(t, y1, y2), slope)
    }
}

fn coordinate(t: f64, a: f64, b: f64) -> f64 {
    let q = 1.0 - t;
    (3.0 * t * q) * (q * a + t * b) + t * t * t
}

fn derivative(t: f64, a: f64, b: f64) -> f64 {
    let q = 1.0 - t;
    3.0 * (q * q * a + 2.0 * q * t * (b - a) + t * t * (1.0 - b))
}
