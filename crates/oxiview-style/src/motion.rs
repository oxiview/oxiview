//! Deterministic scalar motion and timeline scheduling using caller-supplied timestamps.

mod bezier;
mod drag;
mod spring;
mod timed;
mod timeline;

#[cfg(test)]
mod tests;

use std::time::Duration;

pub use bezier::CubicBezier;
pub use drag::DragMotion;
use spring::SpringLeg;
use timed::TimedLeg;
pub use timeline::{Timeline, TimelinePhase, TimelineSample};

/// An input that cannot describe a motion or timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MotionError {
    /// A scalar input was NaN or infinite.
    #[error("motion values must be finite")]
    NonFinite,
    /// A spring parameter was nonfinite or was not strictly positive.
    #[error("spring parameters must be finite and strictly positive")]
    InvalidSpring,
    /// A Bézier control point is nonfinite or its time coordinate is outside [0, 1].
    #[error("cubic Bézier easing requires finite control points with x1 and x2 in [0, 1]")]
    InvalidBezier,
    /// The initial state or derived coefficients exceed the representable range.
    #[error("motion exceeds the numeric range")]
    NumericRange,
    /// The requested change precedes the latest change.
    #[error("motion timestamps must be nondecreasing")]
    NonMonotonicTime,
    /// An absolute timestamp or timeline offset exceeds `Duration::MAX`.
    #[error("motion duration overflows")]
    DurationOverflow,
}

/// The curve used for a new leg of motion.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub enum MotionSpec {
    /// A damped harmonic oscillator.
    Spring(Spring),
    /// An eased transition with an exact end time.
    Timed {
        /// Time from the retarget to the terminal sample. Zero snaps immediately.
        duration: Duration,
        /// Progress curve with a starting velocity correction for live splices.
        easing: Easing,
    },
}

/// Physical coefficients and settling thresholds of a damped spring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    /// Inertial mass.
    pub mass: f64,
    /// Restoring force per unit of displacement.
    pub stiffness: f64,
    /// Damping force per unit of velocity.
    pub damping: f64,
    /// Maximum displacement at rest, in value units.
    pub position_epsilon: f64,
    /// Maximum speed at rest, in value units per second.
    pub velocity_epsilon: f64,
}

impl Default for Spring {
    fn default() -> Self {
        Self {
            mass: 1.0,
            stiffness: 170.0,
            damping: 26.0,
            position_epsilon: 0.001,
            velocity_epsilon: 0.001,
        }
    }
}

/// Progress shapes for a fresh timed leg, where `u` is elapsed time divided by
/// duration. A live splice preserves the incoming velocity with a correction
/// that vanishes at both endpoints. At and after the end time, the sample
/// reports the exact target, zero velocity, and inactive status. Linear and
/// EaseIn can still have nonzero velocity immediately before that time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Easing {
    /// Linear progress `u`.
    Linear,
    /// Quadratic acceleration with progress `u²`.
    EaseIn,
    /// Quadratic deceleration with progress `1 - (1 - u)²`.
    EaseOut,
    /// Symmetric cubic smoothstep `u²(3 - 2u)`.
    EaseInOut,
    /// Cubic Bézier progress from (0, 0) to (1, 1) with two authored control points.
    CubicBezier(CubicBezier),
}

impl Easing {
    /// Creates a cubic Bézier easing from unitless `[x1, y1, x2, y2]`.
    /// Time coordinates are in [0, 1]. Progress coordinates may overshoot.
    ///
    /// # Errors
    /// Returns an error for invalid control points or unrepresentable slopes.
    pub fn cubic_bezier(points: [f64; 4]) -> Result<Self, MotionError> {
        CubicBezier::new(points).map(Self::CubicBezier)
    }
}

/// Position, instantaneous velocity, and activity at a sampled timestamp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionSample {
    /// Scalar position.
    pub value: f64,
    /// Instantaneous velocity in value units per second.
    pub velocity: f64,
    /// Whether the motion or drag tracking is still running.
    pub active: bool,
}

impl MotionSample {
    fn resting(value: f64) -> Self {
        Self {
            value,
            velocity: 0.0,
            active: false,
        }
    }
}

/// A scalar motion that can be sampled in any order without advancing state.
#[derive(Clone, Debug)]
pub struct Motion {
    start: Duration,
    initial: MotionSample,
    target: f64,
    curve: Curve,
}

#[derive(Clone, Debug)]
enum Curve {
    Rest,
    Spring(SpringLeg),
    Timed(TimedLeg),
}

impl Motion {
    /// Start at rest at a finite value.
    ///
    /// # Errors
    /// Returns an error for a non-finite initial value.
    pub fn new(value: f64) -> Result<Self, MotionError> {
        finite(value)?;
        Ok(Self {
            start: Duration::ZERO,
            initial: MotionSample::resting(value),
            target: value,
            curve: Curve::Rest,
        })
    }

    /// Begin a new leg from the position at `at`. Live splices preserve the
    /// incoming velocity. A fresh timed leg starts with its easing's slope.
    ///
    /// Timestamps must be nondecreasing across successful retargets. Sampling
    /// does not affect this order. Validation failures leave the current leg intact.
    ///
    /// # Errors
    /// Returns an error for a timestamp before the current leg, a non-finite target, invalid
    /// motion parameters, or a leg whose values exceed the representable range.
    pub fn retarget(
        &mut self,
        target: f64,
        spec: MotionSpec,
        at: Duration,
    ) -> Result<(), MotionError> {
        if at < self.start {
            return Err(MotionError::NonMonotonicTime);
        }
        let next = Self::from_sample(self.sample(at), target, spec, at)?;
        *self = next;
        Ok(())
    }

    /// Sample at `at`. Times before the most recent retarget clamp to the start
    /// of that leg. A settled leg returns the exact target with zero velocity.
    /// A spring can settle from the first tick after its start, preserving the
    /// incoming value and velocity at the start itself.
    pub fn sample(&self, at: Duration) -> MotionSample {
        let elapsed = at.saturating_sub(self.start);
        match &self.curve {
            Curve::Rest => MotionSample::resting(self.target),
            Curve::Spring(_) if elapsed.is_zero() => MotionSample {
                active: true,
                ..self.initial
            },
            Curve::Spring(leg) => leg.sample(self.initial.value, self.target, elapsed),
            Curve::Timed(leg) => leg.sample(self.initial, self.target, elapsed),
        }
    }

    fn from_sample(
        initial: MotionSample,
        target: f64,
        spec: MotionSpec,
        at: Duration,
    ) -> Result<Self, MotionError> {
        finite(target)?;
        let curve = match spec {
            MotionSpec::Spring(spring) => SpringLeg::prepare(initial, target, spring, at)?,
            MotionSpec::Timed { duration, easing } => {
                TimedLeg::prepare(initial, target, at, duration, easing)?
            }
        };
        Ok(Self {
            start: at,
            initial,
            target,
            curve,
        })
    }
}

fn finite(value: f64) -> Result<(), MotionError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(MotionError::NonFinite)
    }
}

fn positive(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

fn in_range(value: f64) -> Result<f64, MotionError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(MotionError::NumericRange)
    }
}
