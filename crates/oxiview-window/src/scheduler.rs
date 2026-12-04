//! Pure frame scheduling for one window thread. Demand, arming, and suspension
//! remain independent so a resize cannot discard a previously issued opportunity.

use crate::{FrameTiming, LatencyRecord};
use oxiview_platform::{FramePolicy, PhysicalSize, WindowEndpoint};
use std::time::Duration;
use std::{cell::Cell, rc::Rc};

/// Commands to the endpoint. Taking these outputs coalesces frame arming.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Schedule {
    /// Arm one display opportunity.
    pub request_frame: bool,
    /// Absolute backend-clock deadline, or an indefinite event wait.
    pub deadline: Option<Duration>,
}
/// Retained UI work to publish after dispatching events or applying updates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameDemand {
    /// The tree has drawing changes that still need to be painted.
    pub needs_paint: bool,
    /// Style transitions need another presentation timestamp.
    pub style_animation: bool,
    /// Framework scroll momentum needs another presentation timestamp.
    pub scroll_animation: bool,
}
impl FrameDemand {
    pub(super) fn include(&mut self, demand: Self) {
        self.needs_paint |= demand.needs_paint;
        self.style_animation |= demand.style_animation;
        self.scroll_animation |= demand.scroll_animation;
    }

    /// Whether paint or an active animation should arm another frame.
    pub fn needs_frame(self) -> bool {
        self.needs_paint || self.style_animation || self.scroll_animation
    }
}
/// Shared by the scheduler and its retained trees on one window thread.
#[derive(Debug, Default)]
pub(super) struct WindowPolicy {
    policy: Cell<FramePolicy>,
    pending_policy: Cell<Option<FramePolicy>>,
}

impl WindowPolicy {
    pub(super) fn requested(&self) -> FramePolicy {
        self.pending_policy.get().unwrap_or(self.policy.get())
    }

    pub(super) fn request(&self, policy: FramePolicy) {
        self.pending_policy
            .set((policy != self.policy.get()).then_some(policy));
    }

    fn sync(&self, endpoint: &mut dyn WindowEndpoint) -> Result<(), oxiview_platform::Error> {
        if let Some(policy) = self.pending_policy.take() {
            endpoint.set_frame_policy(policy)?;
            self.policy.set(policy);
        }
        Ok(())
    }
}

/// Window-thread demand, display policy, and deadline state.
#[derive(Debug, Default)]
pub struct Scheduler {
    policy: Rc<WindowPolicy>,
    demand: FrameDemand,
    armed: bool,
    suspended: bool,
    timed: Option<Duration>,
    input: Option<Duration>,
}
impl Scheduler {
    pub(super) fn for_window(policy: Rc<WindowPolicy>) -> Self {
        Self {
            policy,
            ..Self::default()
        }
    }

    /// The latest policy requested on this window thread.
    pub fn frame_policy(&self) -> FramePolicy {
        self.policy.requested()
    }

    /// Requests a display policy for the current window turn.
    pub fn set_frame_policy(&mut self, policy: FramePolicy) {
        self.policy.request(policy);
    }

    pub(super) fn sync_policy(
        &self,
        endpoint: &mut dyn WindowEndpoint,
    ) -> Result<(), oxiview_platform::Error> {
        self.policy.sync(endpoint)
    }

    /// Marks application state dirty.
    pub fn invalidate(&mut self) {
        self.demand.needs_paint = true;
    }
    /// Requests opportunities while retained scroll momentum is active.
    /// Dispatch each opportunity to the UI tree, invalidate if it reports
    /// changed drawing, then publish its current animation state again.
    pub fn set_scroll_animation_active(&mut self, active: bool) {
        self.demand.scroll_animation = active;
    }
    /// Publishes work for an explicitly managed tree. An idle update preserves any dirty frame.
    /// Window loops track demand automatically for trees painted by [`crate::Application::paint`].
    pub fn set_ui_frame_demand(&mut self, demand: FrameDemand) {
        self.demand.needs_paint |= demand.needs_paint;
        self.demand.style_animation = demand.style_animation;
        self.demand.scroll_animation = demand.scroll_animation;
    }
    /// Requests a future frame; multiple requests coalesce to the earliest instant.
    pub fn request_at(&mut self, instant: Duration) {
        self.timed = Some(self.timed.map_or(instant, |old| old.min(instant)));
    }
    /// Cancels the timed deadline without discarding dirty work or an armed frame.
    pub fn cancel_timed_request(&mut self) {
        self.timed = None;
    }
    /// System repaint request.
    pub fn redraw(&mut self) {
        self.invalidate();
    }
    /// Attributes input to the pending frame. Call after the application handled
    /// the input; input that left the scheduler clean is not attributed, so it
    /// cannot inflate the latency of a later, unrelated frame.
    pub fn input(&mut self, timestamp: Duration) {
        if self.demand.needs_paint {
            self.input = Some(self.input.map_or(timestamp, |old| old.min(timestamp)));
        }
    }
    /// A deadline wait expired. The caller supplies the expired deadline.
    pub fn deadline_reached(&mut self, instant: Duration) {
        if self.timed.is_some_and(|deadline| deadline <= instant) {
            self.timed = None;
            self.invalidate();
        }
    }
    /// Updates drawable availability. A nonzero resize requires immediate painting.
    pub fn resize(&mut self, size: PhysicalSize) -> bool {
        self.suspended = size.width == 0 || size.height == 0;
        self.demand.needs_paint = true;
        !self.suspended
    }
    /// Consumes a display opportunity; stale opportunities do not paint twice.
    pub fn frame(&mut self) -> bool {
        self.armed = false;
        self.wants_paint()
    }

    pub(super) fn wants_paint(&self) -> bool {
        !self.suspended && (self.demand.needs_paint || self.frame_policy().is_continuous())
    }
    /// Commits a produced frame and returns its input record, if any.
    /// A resize does not disarm a previously requested backend opportunity.
    pub fn produced(
        &mut self,
        timing: FrameTiming,
        submission_timestamp: Duration,
    ) -> Option<LatencyRecord> {
        self.demand.needs_paint = false;
        self.input
            .take()
            .map(|input_capture_timestamp| LatencyRecord {
                input_capture_timestamp,
                submission_timestamp,
                timing,
            })
    }
    /// Takes commands once. Suspended windows retain work until a nonzero resize.
    pub fn schedule(&mut self) -> Schedule {
        self.schedule_if_available(true, false)
    }
    pub(super) fn schedule_if_available(
        &mut self,
        can_arm: bool,
        ui_needs_frame: bool,
    ) -> Schedule {
        let request_frame = can_arm
            && !self.frame_policy().is_continuous()
            && (self.demand.needs_frame() || ui_needs_frame)
            && !self.armed
            && !self.suspended;
        self.armed |= request_frame;
        Schedule {
            request_frame,
            deadline: if self.suspended { None } else { self.timed },
        }
    }
}
