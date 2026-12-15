//! Runtime-toggled per-frame stage profiling measured on the window endpoint clock.
//!
//! Profiling is off by default and costs a single boolean check when disabled.
//! All timestamps and durations come from the backend monotonic clock, never wall-clock time.

use crate::FrameKind;
use oxiview_base::Clock;
use oxiview_platform::WindowId;
use std::{collections::VecDeque, sync::Arc, time::Duration};

/// Ordered stages of a single profiled window frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FrameStage {
    /// Platform event dispatch and application input handling.
    Events,
    /// Local reactive task polling and reactive tree update flush.
    ReactiveFlush,
    /// Layout computation and spatial geometry update.
    Layout,
    /// Retained scene construction or incremental draw update.
    ScenePaint,
    /// Renderer submission, underlay synchronization, and presentation.
    RenderSubmit,
}

impl FrameStage {
    /// All stages in canonical execution order within a frame.
    pub const ALL: [Self; 5] = [
        Self::Events,
        Self::ReactiveFlush,
        Self::Layout,
        Self::ScenePaint,
        Self::RenderSubmit,
    ];

    /// Stable snake-case stage name used in diagnostics and trace exports.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Events => "events",
            Self::ReactiveFlush => "reactive_flush",
            Self::Layout => "layout",
            Self::ScenePaint => "scene_paint",
            Self::RenderSubmit => "render_submit",
        }
    }
}

/// Backend-clock start timestamp and elapsed duration of one frame stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageTiming {
    /// Stage measured by this entry.
    pub stage: FrameStage,
    /// Stage start timestamp on the backend monotonic clock.
    pub start: Duration,
    /// Elapsed stage duration on the backend monotonic clock.
    pub duration: Duration,
}

/// Per-frame stage timing breakdown for one presented window frame.
///
/// Plain data (`Send + Sync`) safe to transfer across threads for developer inspection.
/// All timestamps and durations use the backend monotonic clock domain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameProfile {
    /// Owning window identity.
    pub window_id: WindowId,
    /// Zero-based monotonic index of profiled frames on this window.
    pub frame_index: u64,
    /// Whether this frame was a display vsync or an immediate resize transaction.
    pub frame_kind: FrameKind,
    /// Frame start timestamp on the backend monotonic clock.
    pub frame_start: Duration,
    /// Time spent dispatching events for this frame.
    pub events: Duration,
    /// Time spent polling local tasks and flushing reactive UI updates.
    pub reactive_flush: Duration,
    /// Time spent computing layout.
    pub layout: Duration,
    /// Time spent building or updating the retained scene.
    pub scene_paint: Duration,
    /// Time spent submitting and presenting the scene.
    pub render_submit: Duration,
    /// Total elapsed frame duration on the backend monotonic clock.
    pub total: Duration,
    /// Ordered per-stage timings (`events`, `reactive_flush`, `layout`, `scene_paint`,
    /// `render_submit`).
    pub stages: [StageTiming; 5],
}

/// Bounded FIFO ring buffer of [`FrameProfile`] records.
///
/// Evicts the oldest profile when full. Capacity `0` disables recording.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameProfileRing {
    capacity: usize,
    frames: VecDeque<FrameProfile>,
}

impl FrameProfileRing {
    /// Creates an empty ring holding at most `capacity` recent frames.
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            frames: VecDeque::with_capacity(capacity.min(1024)),
        }
    }

    /// Maximum number of frame profiles retained by this ring.
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Updates the maximum capacity, evicting the oldest entries if shrinking.
    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity;
        while self.frames.len() > capacity {
            self.frames.pop_front();
        }
    }

    /// Number of frame profiles currently buffered.
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Whether no frame profiles are currently buffered.
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Appends a profile, evicting the oldest entry when full.
    /// Does nothing when `capacity` is `0`.
    pub fn push(&mut self, profile: FrameProfile) {
        if self.capacity == 0 {
            return;
        }
        if self.frames.len() >= self.capacity {
            self.frames.pop_front();
        }
        self.frames.push_back(profile);
    }

    /// Copies all buffered profiles in chronological order without clearing the ring.
    pub fn snapshot(&self) -> Vec<FrameProfile> {
        self.frames.iter().cloned().collect()
    }

    /// Drains and returns all buffered profiles in chronological order.
    pub fn drain(&mut self) -> Vec<FrameProfile> {
        self.frames.drain(..).collect()
    }

    /// Removes all buffered profiles while preserving capacity.
    pub fn clear(&mut self) {
        self.frames.clear();
    }

    /// Iterates over buffered profiles in chronological order.
    pub fn iter(&self) -> std::collections::vec_deque::Iter<'_, FrameProfile> {
        self.frames.iter()
    }
}

#[derive(Default)]
struct ActiveFrame {
    frame_start: Duration,
    reactive_flush_start: Option<Duration>,
    reactive_flush: Duration,
    layout_start: Option<Duration>,
    layout: Duration,
    scene_paint_start: Option<Duration>,
    scene_paint: Duration,
    paint_stages_reported: bool,
    render_submit_start: Option<Duration>,
    render_submit: Duration,
}

#[derive(Default)]
pub(crate) struct WindowProfiler {
    ring: FrameProfileRing,
    clock: Option<Arc<dyn Clock + Send + Sync>>,
    next_frame_index: u64,
    pending_events: Duration,
    pending_reactive_flush: Duration,
    active: Option<ActiveFrame>,
}

impl WindowProfiler {
    pub(crate) fn set_clock(&mut self, clock: Option<Arc<dyn Clock + Send + Sync>>) {
        self.clock = clock;
    }

    pub(crate) fn clock_now(&self) -> Option<Duration> {
        self.clock.as_ref().map(|clock| clock.now())
    }

    pub(crate) fn configure(&mut self, capacity: Option<usize>) -> bool {
        match capacity.filter(|cap| *cap > 0) {
            Some(cap) => {
                self.ring.set_capacity(cap);
                true
            }
            None => {
                self.ring.set_capacity(0);
                self.ring.clear();
                self.pending_events = Duration::ZERO;
                self.pending_reactive_flush = Duration::ZERO;
                self.active = None;
                false
            }
        }
    }

    pub(crate) fn snapshot(&self) -> Vec<FrameProfile> {
        self.ring.snapshot()
    }

    pub(crate) fn drain(&mut self) -> Vec<FrameProfile> {
        self.ring.drain()
    }

    pub(crate) fn record_events(&mut self, duration: Duration) {
        self.pending_events = self.pending_events.saturating_add(duration);
    }

    pub(crate) fn record_stage(&mut self, stage: FrameStage, start: Duration, duration: Duration) {
        match stage {
            FrameStage::Events => {
                self.pending_events = self.pending_events.saturating_add(duration);
            }
            FrameStage::ReactiveFlush => {
                if let Some(active) = &mut self.active {
                    active.reactive_flush_start.get_or_insert(start);
                    active.reactive_flush = active.reactive_flush.saturating_add(duration);
                } else {
                    self.pending_reactive_flush =
                        self.pending_reactive_flush.saturating_add(duration);
                }
            }
            FrameStage::Layout => {
                if let Some(active) = &mut self.active {
                    active.paint_stages_reported = true;
                    active.layout_start.get_or_insert(start);
                    active.layout = active.layout.saturating_add(duration);
                }
            }
            FrameStage::ScenePaint => {
                if let Some(active) = &mut self.active {
                    active.paint_stages_reported = true;
                    active.scene_paint_start.get_or_insert(start);
                    active.scene_paint = active.scene_paint.saturating_add(duration);
                }
            }
            FrameStage::RenderSubmit => {
                if let Some(active) = &mut self.active {
                    active.render_submit_start.get_or_insert(start);
                    active.render_submit = active.render_submit.saturating_add(duration);
                }
            }
        }
    }

    pub(crate) fn begin_frame(&mut self, frame_start: Duration) {
        self.active = Some(ActiveFrame {
            frame_start,
            ..ActiveFrame::default()
        });
    }

    pub(crate) fn finish_paint_fallback(&mut self, start: Duration, duration: Duration) {
        if let Some(active) = &mut self.active
            && !active.paint_stages_reported
        {
            active.scene_paint_start = Some(start);
            active.scene_paint = duration;
        }
    }

    pub(crate) fn abort_frame(&mut self) {
        self.active = None;
    }

    pub(crate) fn finish_frame(
        &mut self,
        window_id: WindowId,
        frame_kind: FrameKind,
        frame_end: Duration,
    ) {
        let Some(active) = self.active.take() else {
            return;
        };
        let events = std::mem::take(&mut self.pending_events);
        let reactive_flush =
            std::mem::take(&mut self.pending_reactive_flush).saturating_add(active.reactive_flush);
        let layout = active.layout;
        let scene_paint = active.scene_paint;
        let render_submit = active.render_submit;

        let frame_start = active.frame_start;
        let events_start = frame_start;
        let events_end = events_start.saturating_add(events);
        let reactive_start = active
            .reactive_flush_start
            .unwrap_or(events_end)
            .max(events_end);
        let reactive_end = reactive_start.saturating_add(reactive_flush);
        let layout_start = active
            .layout_start
            .unwrap_or(reactive_end)
            .max(reactive_end);
        let layout_end = layout_start.saturating_add(layout);
        let scene_paint_start = active
            .scene_paint_start
            .unwrap_or(layout_end)
            .max(layout_end);
        let scene_paint_end = scene_paint_start.saturating_add(scene_paint);
        let render_submit_start = active
            .render_submit_start
            .unwrap_or(scene_paint_end)
            .max(scene_paint_end);
        let render_submit_end = render_submit_start.saturating_add(render_submit);

        let stages = [
            StageTiming {
                stage: FrameStage::Events,
                start: events_start,
                duration: events,
            },
            StageTiming {
                stage: FrameStage::ReactiveFlush,
                start: reactive_start,
                duration: reactive_flush,
            },
            StageTiming {
                stage: FrameStage::Layout,
                start: layout_start,
                duration: layout,
            },
            StageTiming {
                stage: FrameStage::ScenePaint,
                start: scene_paint_start,
                duration: scene_paint,
            },
            StageTiming {
                stage: FrameStage::RenderSubmit,
                start: render_submit_start,
                duration: render_submit,
            },
        ];

        let stage_span = render_submit_end.saturating_sub(frame_start);
        let elapsed = frame_end.saturating_sub(frame_start);
        let total = elapsed.max(stage_span);
        let frame_index = self.next_frame_index;
        self.next_frame_index = self.next_frame_index.saturating_add(1);

        self.ring.push(FrameProfile {
            window_id,
            frame_index,
            frame_kind,
            frame_start,
            events,
            reactive_flush,
            layout,
            scene_paint,
            render_submit,
            total,
            stages,
        });
    }
}

#[cfg(test)]
#[path = "profiling_tests.rs"]
mod tests;
