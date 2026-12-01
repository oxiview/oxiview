//! Evaluates and validates ordered motion segments against explicit time inputs.

use std::time::Duration;

use super::MotionError;

/// A schedule of clips with stable depth-first indices.
///
/// Clip durations are independent of the motions sampled within those clips.
#[derive(Clone, Debug)]
pub struct Timeline {
    duration: Duration,
    clips: Vec<Clip>,
}

#[derive(Clone, Copy, Debug)]
struct Clip {
    start: Duration,
    end: Duration,
}

/// A clip's state at a timeline timestamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelinePhase {
    /// The timestamp precedes the clip start.
    Pending,
    /// The clip has started and its end lies in the future.
    Active,
    /// The timestamp is at or beyond the clip end.
    Finished,
}

/// A clip sampled at an elapsed time in its outer timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineSample {
    /// Zero-based depth-first leaf index, in constructor order.
    pub index: usize,
    /// Clip start relative to the outer timeline.
    pub start: Duration,
    /// Elapsed clip time, clamped between zero and the clip duration.
    pub elapsed: Duration,
    /// Clip scheduling state.
    pub phase: TimelinePhase,
}

impl Timeline {
    /// Create one clip. A zero-duration clip finishes at its start instant.
    pub fn clip(duration: Duration) -> Self {
        Self {
            duration,
            clips: vec![Clip {
                start: Duration::ZERO,
                end: duration,
            }],
        }
    }

    /// Start `child` after `delay`.
    ///
    /// # Errors
    /// Returns an error if adding the delay overflows the timeline duration.
    pub fn delayed(delay: Duration, mut child: Self) -> Result<Self, MotionError> {
        let duration = checked_add(delay, child.duration)?;
        for clip in &mut child.clips {
            clip.start = checked_add(delay, clip.start)?;
            clip.end = checked_add(delay, clip.end)?;
        }
        child.duration = duration;
        Ok(child)
    }

    /// Start all children together. The duration is the longest child's span.
    ///
    /// # Errors
    /// This composition uses the maximum existing duration and always returns the combined
    /// timeline.
    pub fn parallel(children: Vec<Self>) -> Result<Self, MotionError> {
        let mut result = Self::empty();
        for child in children {
            result.duration = result.duration.max(child.duration);
            result.clips.extend(child.clips);
        }
        Ok(result)
    }

    /// Start each child after the full scheduled duration of its predecessor.
    ///
    /// # Errors
    /// Returns an error if the sum of child durations is unrepresentable.
    pub fn sequence(children: Vec<Self>) -> Result<Self, MotionError> {
        let mut result = Self::empty();
        for child in children {
            let child = Self::delayed(result.duration, child)?;
            result.duration = child.duration;
            result.clips.extend(child.clips);
        }
        Ok(result)
    }

    /// Start each child `spacing` after the start of its predecessor.
    ///
    /// # Errors
    /// Returns an error if a child start or end time is unrepresentable.
    pub fn stagger(spacing: Duration, children: Vec<Self>) -> Result<Self, MotionError> {
        let mut result = Self::empty();
        let mut start = Duration::ZERO;
        let mut children = children.into_iter().peekable();
        while let Some(child) = children.next() {
            let child = Self::delayed(start, child)?;
            result.duration = result.duration.max(child.duration);
            result.clips.extend(child.clips);
            if children.peek().is_some() {
                start = checked_add(start, spacing)?;
            }
        }
        Ok(result)
    }

    /// The complete scheduled duration, including delays.
    pub fn duration(&self) -> Duration {
        self.duration
    }

    /// Sample all leaves in depth-first order at `elapsed`.
    pub fn sample(&self, elapsed: Duration) -> Vec<TimelineSample> {
        self.clips
            .iter()
            .enumerate()
            .map(|(index, clip)| TimelineSample {
                index,
                start: clip.start,
                elapsed: elapsed.min(clip.end).saturating_sub(clip.start),
                phase: if elapsed < clip.start {
                    TimelinePhase::Pending
                } else if elapsed < clip.end {
                    TimelinePhase::Active
                } else {
                    TimelinePhase::Finished
                },
            })
            .collect()
    }

    /// Whether any clip is active at `elapsed`. This query allocates nothing.
    pub fn is_active(&self, elapsed: Duration) -> bool {
        self.clips
            .iter()
            .any(|clip| clip.start <= elapsed && elapsed < clip.end)
    }

    /// The earliest strictly future clip start relative to the timeline origin.
    /// Zero-duration clips are included. This query allocates nothing.
    pub fn next_pending_start(&self, elapsed: Duration) -> Option<Duration> {
        self.clips
            .iter()
            .map(|clip| clip.start)
            .filter(|&start| start > elapsed)
            .min()
    }

    fn empty() -> Self {
        Self {
            duration: Duration::ZERO,
            clips: Vec::new(),
        }
    }
}

fn checked_add(left: Duration, right: Duration) -> Result<Duration, MotionError> {
    left.checked_add(right).ok_or(MotionError::DurationOverflow)
}
