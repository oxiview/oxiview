//! Samples deterministic drag motion in logical points from explicit elapsed time.

use std::time::Duration;

use super::{Motion, MotionError, MotionSample, MotionSpec, finite, in_range};

/// Timestamped drag tracking with a velocity estimate for release.
#[derive(Clone, Debug)]
pub struct DragMotion {
    latest: Point,
    previous: Option<Point>,
    velocity: f64,
}

#[derive(Clone, Copy, Debug)]
struct Point {
    value: f64,
    at: Duration,
}

impl DragMotion {
    /// Velocity expires at this age after the latest drag update.
    pub const VELOCITY_TIMEOUT: Duration = Duration::from_millis(100);

    /// Begin tracking a finite value at `at`, with zero velocity.
    ///
    /// # Errors
    /// Returns an error for a non-finite value.
    pub fn new(value: f64, at: Duration) -> Result<Self, MotionError> {
        finite(value)?;
        Ok(Self {
            latest: Point { value, at },
            previous: None,
            velocity: 0.0,
        })
    }

    /// Record a drag position. Updates at the latest timestamp replace that
    /// sample and reuse the previous distinct timestamp as their baseline.
    /// Older timestamps and unrepresentable velocities leave tracking intact.
    ///
    /// # Errors
    /// Returns an error for a non-finite position, an older monotonic timestamp, or an
    /// unrepresentable velocity.
    pub fn update(&mut self, value: f64, at: Duration) -> Result<(), MotionError> {
        finite(value)?;
        let previous = match at.cmp(&self.latest.at) {
            std::cmp::Ordering::Less => return Err(MotionError::NonMonotonicTime),
            std::cmp::Ordering::Equal => self.previous,
            std::cmp::Ordering::Greater => Some(self.latest),
        };
        let velocity = match previous {
            Some(previous) => {
                let seconds = (at - previous.at).as_secs_f64();
                let distance = value - previous.value;
                let velocity = if distance.is_finite() {
                    distance / seconds
                } else {
                    // A difference can overflow even when its rate fits.
                    value / seconds - previous.value / seconds
                };
                in_range(velocity)?
            }
            None => 0.0,
        };
        self.latest = Point { value, at };
        self.previous = previous;
        self.velocity = velocity;
        Ok(())
    }

    /// Return the latest tracked value. Earlier times clamp to the latest
    /// update. At or beyond [`Self::VELOCITY_TIMEOUT`], velocity is zero.
    /// Tracking stays active until the caller ends the drag.
    pub fn sample(&self, at: Duration) -> MotionSample {
        let age = at.saturating_sub(self.latest.at);
        MotionSample {
            value: self.latest.value,
            velocity: if age < Self::VELOCITY_TIMEOUT {
                self.velocity
            } else {
                0.0
            },
            active: true,
        }
    }

    /// Create independent motion from the latest drag position and its current
    /// velocity. A stationary or expired drag starts a fresh timed leg. The
    /// release timestamp must be at or after the latest update.
    ///
    /// # Errors
    /// Returns an error for an older monotonic timestamp, invalid target or motion parameters,
    /// or motion outside the representable range.
    pub fn release(
        &self,
        target: f64,
        spec: MotionSpec,
        at: Duration,
    ) -> Result<Motion, MotionError> {
        if at < self.latest.at {
            return Err(MotionError::NonMonotonicTime);
        }
        let mut initial = self.sample(at);
        initial.active = initial.velocity != 0.0;
        Motion::from_sample(initial, target, spec, at)
    }
}
