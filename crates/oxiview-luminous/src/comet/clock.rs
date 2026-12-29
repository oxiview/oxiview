//! Monotonic, renderer-independent timing for continuous and single-orbit trails.
//! Each clock owns its phase and accepts timestamps from one time base.

use super::{CometMode, CometTrailOptions, REDUCED_MOTION_PHASE};
use std::time::Duration;

const PAUSED_INTENSITY: f64 = 0.36;

/// One sample shared by the strokes and their associated glow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CometFrame {
    /// Clockwise fraction of the perimeter, wrapped at one turn.
    pub phase: f64,
    /// Unitless brightness multiplier in the inclusive range `0.0..=1.0`.
    pub intensity: f64,
    /// Whether the clock needs another animation frame.
    pub active: bool,
}

/// A per-instance orbit clock. The initial frame is a quiet, stationary highlight.
#[derive(Clone, Debug)]
pub struct CometClock {
    last: Duration,
    // A completed shot stays at one until an explicit restart or a mode change.
    shot: Option<f64>,
    frame: CometFrame,
}

impl CometFrame {
    /// Offsets this sample by a signed fraction of a turn, preserving brightness
    /// and frame demand. Non-finite offsets leave the sample unchanged.
    #[must_use]
    pub fn shifted(self, offset: f64) -> Self {
        if !offset.is_finite() {
            return self;
        }
        Self {
            phase: (self.phase + offset.fract()).rem_euclid(1.0),
            ..self
        }
    }
}

impl Default for CometClock {
    fn default() -> Self {
        Self {
            last: Duration::ZERO,
            shot: None,
            frame: CometFrame {
                phase: REDUCED_MOTION_PHASE,
                intensity: PAUSED_INTENSITY,
                active: false,
            },
        }
    }
}

impl CometClock {
    /// Advances to the monotonic presentation timestamp `at`. Only the current
    /// frame interval uses the supplied period in milliseconds, with a 1 ms minimum.
    /// Pass `running = false` to hold and dim the frame. Resuming excludes idle time.
    /// Entering [`CometMode::OneShot`] starts one orbit on its first running sample.
    pub fn sample(
        &mut self,
        at: Duration,
        options: &CometTrailOptions,
        running: bool,
    ) -> CometFrame {
        if options.mode != CometMode::OneShot {
            self.shot = None;
        } else if running && self.shot.is_none() {
            self.restart(at);
        }
        let step = if running && self.frame.active {
            at.saturating_sub(self.last).as_secs_f64() * 1000.0 / options.period_ms.max(1) as f64
        } else {
            0.0
        };
        self.frame = if let Some(progress) = &mut self.shot {
            *progress = (*progress + step).min(1.0);
            one_shot(*progress)
        } else {
            CometFrame {
                phase: (self.frame.phase + step.fract()).fract(),
                intensity: 1.0,
                active: true,
            }
        };
        if !running {
            self.frame.intensity *= PAUSED_INTENSITY;
            self.frame.active = false;
        }
        self.last = self.last.max(at);
        self.frame
    }

    /// Returns the last sample without consuming any time.
    #[must_use]
    pub const fn current(&self) -> CometFrame {
        self.frame
    }

    /// Suspends frame demand when a surface is hidden. The current phase and
    /// intensity are preserved, and the next sample excludes the hidden interval.
    pub fn pause(&mut self) {
        self.frame.active = false;
    }

    /// Starts a fresh orbit at monotonic input timestamp `at`, in the same time
    /// base as [`Self::sample`]. The next sample includes time since that input.
    pub fn restart(&mut self, at: Duration) {
        self.last = at;
        self.shot = Some(0.0);
        self.frame = one_shot(0.0);
    }
}

fn one_shot(t: f64) -> CometFrame {
    // Exact period boundaries can be a few ulps short after repeated additions.
    if 1.0 - t <= 64.0 * f64::EPSILON {
        return CometFrame {
            phase: 0.0,
            intensity: 0.0,
            active: false,
        };
    }
    // Fade in over 10% of the orbit time and out over the final quarter.
    let fade = (t / 0.10).min((1.0 - t) / 0.25).min(1.0);
    CometFrame {
        phase: t + 0.4 * t * (1.0 - t),
        intensity: fade * fade * (3.0 - 2.0 * fade),
        active: true,
    }
}

#[cfg(test)]
mod tests;
