//! Samples duration-based motion using a caller-supplied elapsed time.

use std::time::Duration;

use super::{Curve, Easing, MotionError, MotionSample, in_range};

#[derive(Clone, Debug)]
pub(super) struct TimedLeg {
    duration: Duration,
    easing: Easing,
    distance: f64,
    rate: f64,
}

impl TimedLeg {
    pub(super) fn prepare(
        initial: MotionSample,
        target: f64,
        at: Duration,
        duration: Duration,
        easing: Easing,
    ) -> Result<Curve, MotionError> {
        at.checked_add(duration)
            .ok_or(MotionError::DurationOverflow)?;
        if duration.is_zero() || (initial.value == target && initial.velocity == 0.0) {
            return Ok(Curve::Rest);
        }
        let distance = in_range(target - initial.value)?;
        let seconds = duration.as_secs_f64();
        let rate = in_range(distance / seconds)?;

        // Named curves stay within [0, 1]. Bézier ordinates and their splice
        // correction can overshoot either endpoint.
        let correction = initial.velocity * (seconds / 6.0);
        let slope_limit = match (easing, initial.active) {
            (Easing::CubicBezier(curve), _) => {
                let excursion = distance.abs() * curve.progress_bound();
                in_range(initial.value.abs().max(target.abs()) + excursion + correction.abs())?;
                curve.slope_bound()
            }
            (Easing::Linear, false) => 1.0,
            (Easing::EaseIn, _) | (Easing::EaseOut, false) => 2.0,
            _ => 1.5,
        };
        in_range(slope_limit * rate.abs() + initial.velocity.abs())?;
        let edge = if correction.is_sign_negative() {
            initial.value.min(target)
        } else {
            initial.value.max(target)
        };
        in_range(edge + correction)?;
        Ok(Curve::Timed(Self {
            duration,
            easing,
            distance,
            rate,
        }))
    }

    pub(super) fn sample(
        &self,
        initial: MotionSample,
        target: f64,
        elapsed: Duration,
    ) -> MotionSample {
        if elapsed >= self.duration {
            return MotionSample::resting(target);
        }
        let seconds = self.duration.as_secs_f64();
        let elapsed_seconds = elapsed.as_secs_f64();
        let u = elapsed_seconds / seconds;
        let remaining = (self.duration - elapsed).as_secs_f64();
        let q = remaining / seconds;
        let (progress, rest, slope) = self.easing.progress_and_slope(u, q, initial.active);
        if elapsed.is_zero() {
            return MotionSample {
                value: initial.value,
                velocity: if initial.active {
                    initial.velocity
                } else {
                    self.rate * slope
                },
                active: true,
            };
        }
        // Evaluate from the nearer endpoint to retain precision when progress
        // is tiny or nearly complete.
        let base = if progress <= rest {
            self.distance.mul_add(progress, initial.value)
        } else {
            self.distance.mul_add(-rest, target)
        };
        let base = match self.easing {
            Easing::CubicBezier(_) => base,
            _ => base.clamp(initial.value.min(target), initial.value.max(target)),
        };
        let offset_time = elapsed_seconds * q * q;
        MotionSample {
            value: initial.velocity.mul_add(offset_time, base),
            velocity: initial
                .velocity
                .mul_add(q * (q - 2.0 * u), self.rate * slope),
            active: true,
        }
    }
}

impl Easing {
    fn progress_and_slope(self, u: f64, q: f64, live: bool) -> (f64, f64, f64) {
        // For live splices, the position correction is the difference between
        // incoming and base start velocities times elapsed*q². Fold the base
        // part into progress, its complement, and slope to avoid cancellation
        // near the start. The sampler adds the incoming part separately.
        match (self, live) {
            (Self::CubicBezier(curve), _) => curve.sample(u, q, live),
            (Self::Linear, false) => (u, q, 1.0),
            (Self::Linear, true) => (u * u * (1.0 + q), q * (1.0 + u * q), u * (1.0 + 3.0 * q)),
            (Self::EaseIn, _) => (u * u, q * (1.0 + u), 2.0 * u),
            (Self::EaseOut, false) => (u * (1.0 + q), q * q, 2.0 * q),
            (Self::EaseOut, true) | (Self::EaseInOut, _) => (
                u * u * (1.0 + 2.0 * q),
                q * q * (1.0 + 2.0 * u),
                6.0 * (u * q).min(0.25),
            ),
        }
    }
}
