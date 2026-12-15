//! Window scheduling and turn execution on the assigned window thread. Hosts
//! publish per-tree frame demand through [`WindowFrameSlot`] and [`WindowFrameContext`].
//! Successful presentation commits pending frame work and input attribution.

mod profiling;
mod scheduler;
mod task;
mod turn;
mod underlay;
pub use underlay::PaintedUnderlay;
mod window_options;
mod window_runtime;

pub use profiling::{FrameProfile, FrameProfileRing, FrameStage, StageTiming};
pub use scheduler::{FrameDemand, Schedule, Scheduler};
pub use task::{WindowTask, WindowTurn, run_window, run_window_with_options};
pub use window_options::WindowRunOptions;
pub use window_runtime::{
    WindowFrameContext, WindowFrameLink, WindowFrameSlot, current_window_clock_now,
    current_window_id, frame_profiles, frame_profiling_enabled, set_frame_profiling,
    take_frame_profiles,
};

#[cfg(test)]
use turn::window_loop;

use oxiview_platform::{
    PhysicalSize, PlatformCommand, SystemPreferences, WindowEvent, WindowWaker,
};
use oxiview_scene::{NodeId as SceneNodeId, Scene};
use std::time::Duration;

/// Failures terminate this window loop; affected state is never resumed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A window-owned reactive task or executor operation failed.
    #[error("window reactive runtime failed: {0}")]
    Reactive(#[from] oxiview_reactive::ReactiveError),
    /// Retained UI tree, layout, or event handling failed.
    #[error("UI operation failed: {0}")]
    Ui(#[source] Box<dyn std::error::Error + Send + Sync>),
    /// Platform command or event reception failed.
    #[error("platform operation failed: {0}")]
    Platform(#[from] oxiview_platform::Error),
    /// Application event handling or painting failed.
    #[error("application failed: {0}")]
    Application(String),
    /// Presenter configuration or presentation failed.
    #[error("presentation failed: {0}")]
    Present(String),
    /// Unexpected unwind at the window-thread boundary.
    #[error("window thread panicked")]
    Panicked,
}

/// Why a frame was produced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameKind {
    /// Requested display opportunity.
    Vsync,
    /// Immediate resize transaction.
    Resize,
}
/// Timing supplied by the backend in its monotonic clock domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameTiming {
    /// Expected visibility time on the backend clock.
    pub predicted_presentation_timestamp: Duration,
    /// Display interval for this frame.
    pub refresh_interval: Duration,
    /// Vsync or immediate resize.
    pub kind: FrameKind,
}
/// Input-to-predicted-presentation data for one successfully presented frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LatencyRecord {
    /// Earliest input capture consumed since the preceding produced frame.
    pub input_capture_timestamp: Duration,
    /// Backend timing, including the frame kind.
    pub timing: FrameTiming,
    /// Endpoint clock sampled immediately after the presenter returned Presented.
    pub submission_timestamp: Duration,
}
impl LatencyRecord {
    /// Framework capture-to-submission latency, excluding compositor delay.
    pub fn submit_latency(&self) -> Option<Duration> {
        self.submission_timestamp
            .checked_sub(self.input_capture_timestamp)
    }
    /// Returns None for inconsistent future-dated input, rather than underflowing.
    pub fn latency(&self) -> Option<Duration> {
        self.timing
            .predicted_presentation_timestamp
            .checked_sub(self.input_capture_timestamp)
    }
}
/// Backend-clock observation of a frame submitted for presentation.
/// This is submission evidence, not confirmation that the display scanned it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameSubmission {
    /// Backend timing supplied for this frame.
    pub timing: FrameTiming,
    /// Endpoint clock sampled after the presenter returned Presented.
    pub submission_timestamp: Duration,
    /// Input attribution, absent when this frame consumed no pending input.
    pub latency: Option<LatencyRecord>,
}
/// Scene and its selected root, in physical window pixels.
pub struct PaintedScene {
    /// System views in logical window coordinates at this frame.
    pub native_views: oxiview_platform::NativeChildViews,
    /// Independently presented content beneath the entire UI.
    pub underlay: Option<PaintedUnderlay>,
    /// Retained scene instructions.
    pub scene: Scene,
    /// Subtree to present.
    pub root: SceneNodeId,
}
/// Application code runs only on the window thread and need not be Send.
pub trait Application {
    /// Receives the initial platform preferences before the first window event.
    fn initialize_preferences(&mut self, _preferences: SystemPreferences) -> Result<(), Error> {
        Ok(())
    }
    /// Handles events and requests invalidation or future frames through the scheduler.
    /// The waker can be shared with cross-thread work producers.
    fn event(
        &mut self,
        event: &WindowEvent,
        scheduler: &mut Scheduler,
        waker: &WindowWaker,
    ) -> Result<(), Error>;
    /// Paints a scene at the supplied monotonic frame timing and physical pixel size.
    /// The scale factor maps logical window points to physical pixels. Trees painted
    /// here use this frame's timing and register their demand with this window.
    ///
    /// # Errors
    /// Returns the application or UI error that prevented painting.
    fn paint(
        &mut self,
        timing: FrameTiming,
        size: PhysicalSize,
        scale_factor: f64,
    ) -> Result<PaintedScene, Error>;
    /// Whether user close intent should close this window. Defaults to true.
    fn should_close(&mut self) -> bool {
        true
    }
    /// Publishes current text input and drains platform requests on the window thread.
    ///
    /// Called after initialization, after event and close-intent handling, and
    /// again if the turn paints. Appending commands does not request a frame.
    /// Send `PlatformCommand::Close` to finish a previously deferred close.
    fn flush_platform(&mut self, _commands: &mut Vec<PlatformCommand>) -> Result<(), Error> {
        Ok(())
    }
    /// Receives each successful submission, including frames without input.
    /// Submission does not confirm display scanout. The default preserves the
    /// existing `presented` callback and calls it exactly once.
    fn frame_submitted(&mut self, frame: FrameSubmission) {
        self.presented(frame.latency);
    }
    /// Receives optional input latency through the default submission hook.
    fn presented(&mut self, _record: Option<LatencyRecord>) {}
}
/// Result of a presentation attempt, independent of the renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentationOutcome {
    /// The frame was submitted for presentation.
    Presented,
    /// No frame was presented; retain pending work and retry at the next vsync.
    Skipped,
}
/// Renderer-independent presentation boundary, used only on the window thread.
pub trait Presenter {
    /// Prepares one ordinary frame. A pending presenter notifies the waker
    /// after publishing its result. Resize transactions use configure/present
    /// directly, and configure discards any earlier preparation.
    fn prepare_frame(&mut self, _waker: &WindowWaker) -> Result<std::task::Poll<()>, Error> {
        Ok(std::task::Poll::Ready(()))
    }
    /// Accepts a particular display opportunity. A native drawable source can
    /// decline an expired opportunity before the application paints.
    fn prepare_frame_for(
        &mut self,
        waker: &WindowWaker,
        _timing: FrameTiming,
    ) -> Result<std::task::Poll<bool>, Error> {
        self.prepare_frame(waker).map(|state| state.map(|()| true))
    }
    /// Configures the surface in physical pixels before a resize paint. The scale
    /// factor maps logical window points to physical pixels. A zero size suspends it.
    ///
    /// # Errors
    /// Returns a presentation error if the surface cannot be configured.
    fn configure(
        &mut self,
        size: PhysicalSize,
        scale_factor: f64,
        display_sync: bool,
    ) -> Result<(), Error>;
    /// Presents the complete selected scene and maps failures into window errors.
    fn present(&mut self, scene: &PaintedScene) -> Result<PresentationOutcome, Error>;
}
#[cfg(test)]
mod frame_submission_tests;
#[cfg(test)]
mod resize_retry_tests;
#[cfg(test)]
mod tests;
