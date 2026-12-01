//! Cross-thread control and diagnostic queries for a native run. AppKit operations
//! are dispatched to the main thread, and observations can outlive the run.

use super::MetalTiming;
#[cfg(feature = "presentation-diagnostics")]
use super::native_time;
#[cfg(feature = "diagnostics")]
use super::natives;
#[cfg(feature = "diagnostics")]
use super::{MetalDisplayUpdate, endpoint::DiagnosticInput, resize::physical};
use super::{Shared, failure, metal_frames::MetalFrames};
#[cfg(feature = "presentation-diagnostics")]
use super::{find, presentation_probe, startup_ordering};
#[cfg(feature = "presentation-diagnostics")]
use objc2_foundation::MainThreadMarker;
#[cfg(feature = "diagnostics")]
use objc2_foundation::{NSPoint, NSRect, NSSize};
#[cfg(feature = "diagnostics")]
use oxiview_base::Point;
#[cfg(feature = "diagnostics")]
use oxiview_platform::PhysicalSize;
#[cfg(feature = "presentation-diagnostics")]
use oxiview_platform::WindowId;
use oxiview_platform::{Error, EventLoopDispatcher};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};
#[cfg(feature = "presentation-diagnostics")]
use std::time::Duration;

/// Cross-thread close control and display-link event counters for native runs.
#[derive(Clone, Default)]
pub struct MacOsControl {
    state: Arc<Mutex<ControlState>>,
    pub(super) frames: Arc<AtomicU64>,
}

#[derive(Default)]
struct ControlState {
    dispatcher: Option<EventLoopDispatcher>,
    #[cfg(feature = "diagnostics")]
    windows: Vec<std::sync::Weak<Shared>>,
    // Opt-in observations may be read after the run ends.
    timing: Vec<MetalFrames>,
    #[cfg(feature = "presentation-diagnostics")]
    feedback: Vec<(WindowId, Arc<presentation_probe::Feedback>)>,
}

pub(super) struct ActiveDispatch(Arc<Mutex<ControlState>>);

impl Drop for ActiveDispatch {
    fn drop(&mut self) {
        let dispatcher = self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .dispatcher
            .take();
        drop(dispatcher);
    }
}

impl MacOsControl {
    /// Reports the last AppKit key and exposure state of a diagnostic window.
    #[cfg(feature = "presentation-diagnostics")]
    pub fn diagnostic_key_window_exposed(&self, window: WindowId) -> Result<bool, Error> {
        let state = self.state.lock().map_err(|_| failure("control poisoned"))?;
        state
            .feedback
            .iter()
            .find(|(id, _)| *id == window)
            .map(|(_, feedback)| feedback.key_exposed.load(Ordering::Acquire))
            .ok_or_else(|| failure("missing window presentation diagnostics"))
    }

    /// Orders an eligible diagnostic window to the front on the AppKit thread.
    /// Call from a worker. The reply gives the host time immediately before
    /// ordering and whether AppKit already considered the window exposed.
    #[cfg(feature = "presentation-diagnostics")]
    pub fn diagnostic_order_front(
        &self,
        id: WindowId,
        deadline: std::time::Instant,
    ) -> Result<(Duration, bool), Error> {
        if MainThreadMarker::new().is_some() {
            return Err(failure(
                "diagnostic window ordering requires a worker thread",
            ));
        }
        let dispatcher = self
            .state
            .lock()
            .map_err(|_| failure("control poisoned"))?
            .dispatcher
            .clone()
            .ok_or_else(|| failure("AppKit event loop is inactive"))?;
        let (send, receive) = std::sync::mpsc::channel();
        dispatcher.dispatch(move |_| {
            let result = find(id).ok_or(Error::WindowDestroyed).and_then(|window| {
                if !window.shared.feedback.diagnostics.load(Ordering::Relaxed)
                    || !startup_ordering::can_order_window(&window)
                {
                    return Err(failure("diagnostic window cannot be ordered to the front"));
                }
                let exposed = window.is_exposed();
                let requested_at = native_time();
                window.window.makeKeyAndOrderFront(None);
                window.record_key_exposure();
                Ok((requested_at, exposed))
            });
            let _ = send.send(result);
        })?;
        receive
            .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            .map_err(|error| {
                failure(&format!("AppKit window ordering did not complete: {error}"))
            })?
    }

    pub(super) fn register_dispatcher(
        &self,
        dispatcher: EventLoopDispatcher,
    ) -> Result<ActiveDispatch, Error> {
        let mut state = self.state.lock().map_err(|_| failure("control poisoned"))?;
        state.dispatcher = Some(dispatcher);
        Ok(ActiveDispatch(self.state.clone()))
    }

    pub(super) fn register(&self, window: &Arc<Shared>, timing: bool) -> Result<(), Error> {
        let mut state = self.state.lock().map_err(|_| failure("control poisoned"))?;
        #[cfg(feature = "diagnostics")]
        state.windows.push(Arc::downgrade(window));
        if timing && let Some(metal) = &window.metal {
            state.timing.push(metal.clone());
        }
        #[cfg(feature = "presentation-diagnostics")]
        if window.feedback.diagnostics.load(Ordering::Relaxed) {
            state.feedback.push((window.id, window.feedback.clone()));
        }
        #[cfg(not(any(feature = "diagnostics", feature = "presentation-diagnostics")))]
        if !timing {
            let _ = &mut state;
        }
        Ok(())
    }

    pub(super) fn unregister(&self, window: &Arc<Shared>) {
        #[cfg(feature = "diagnostics")]
        if let Ok(mut state) = self.state.lock() {
            state
                .windows
                .retain(|entry| entry.as_ptr() != Arc::as_ptr(window));
        }
        #[cfg(not(feature = "diagnostics"))]
        let _ = window;
    }

    #[cfg(feature = "diagnostics")]
    fn live_windows(&self) -> Result<Vec<Arc<Shared>>, Error> {
        let state = self.state.lock().map_err(|_| failure("control poisoned"))?;
        Ok(state
            .windows
            .iter()
            .filter_map(std::sync::Weak::upgrade)
            .collect())
    }

    /// Drains the system's display-link updates, including callbacks without a frame request.
    #[cfg(feature = "diagnostics")]
    pub fn diagnostic_metal_display_updates(&self) -> Result<Vec<MetalDisplayUpdate>, Error> {
        let state = self.state.lock().map_err(|_| failure("control poisoned"))?;
        let mut updates = Vec::new();
        for (_, feedback) in &state.feedback {
            let mut observed = feedback
                .display_updates
                .lock()
                .map_err(|_| failure("display observation poisoned"))?;
            updates.append(&mut observed);
        }
        Ok(updates)
    }
    /// Drains opt-in raw CAMetalDisplayLink timing for this run.
    pub fn metal_timing(&self) -> Result<Vec<MetalTiming>, Error> {
        let state = self.state.lock().map_err(|_| failure("control poisoned"))?;
        Ok(state.timing.iter().flat_map(MetalFrames::drain).collect())
    }

    /// Programmatically changes the only diagnostic window's AppKit position and
    /// content size. This does not enter AppKit's mouse or live-resize tracking.
    /// Call from a worker. Returns the physical content size after the change.
    #[cfg(feature = "diagnostics")]
    pub fn diagnostic_move_and_resize(
        &self,
        offset: Point,
        content_size: oxiview_base::Size,
        deadline: std::time::Instant,
    ) -> Result<PhysicalSize, Error> {
        if MainThreadMarker::new().is_some() {
            return Err(failure(
                "diagnostic window geometry requires a worker thread",
            ));
        }
        if !offset.x().is_finite()
            || !offset.y().is_finite()
            || !content_size.width().is_finite()
            || !content_size.height().is_finite()
            || content_size.width() <= 0.0
            || content_size.height() <= 0.0
        {
            return Err(failure("invalid diagnostic window geometry"));
        }
        let dispatcher = self
            .state
            .lock()
            .map_err(|_| failure("control poisoned"))?
            .dispatcher
            .clone()
            .ok_or_else(|| failure("AppKit event loop is inactive"))?;
        let (send, receive) = std::sync::mpsc::channel();
        dispatcher.dispatch(move |_| {
            let run = || {
                if std::time::Instant::now() >= deadline {
                    return Err(failure("diagnostic window geometry request expired"));
                }
                let windows = natives();
                let [w] = windows.as_slice() else {
                    return Err(failure("diagnostics require exactly one window"));
                };
                if !w.shared.feedback.diagnostics.load(Ordering::Relaxed) || w.is_closed() {
                    return Err(failure("missing open diagnostic window"));
                }
                let old = w.window.frame();
                let old_size = physical(w.view.bounds().size, w.window.backingScaleFactor());
                let mut target = w.window.frameRectForContentRect(NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(content_size.width(), content_size.height()),
                ));
                target.origin = NSPoint::new(old.origin.x + offset.x(), old.origin.y + offset.y());
                w.window.setFrame_display(target, true);
                let actual = w.window.frame();
                let size = physical(w.view.bounds().size, w.window.backingScaleFactor());
                if actual.origin == old.origin || actual.size == old.size || size == old_size {
                    return Err(failure(
                        "AppKit did not change window position and content size",
                    ));
                }
                Ok(size)
            };
            let _ = send.send(run());
        })?;
        receive
            .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            .map_err(|error| {
                failure(&format!("AppKit geometry change did not complete: {error}"))
            })?
    }

    /// ID of the last drawable acquired by the single-window diagnostics probe.
    #[cfg(feature = "diagnostics")]
    pub fn diagnostic_acquired_drawable(&self) -> u64 {
        self.state
            .lock()
            .ok()
            .and_then(|state| {
                state
                    .feedback
                    .first()
                    .map(|(_, feedback)| feedback.acquired.load(Ordering::Acquire))
            })
            .unwrap_or(0)
    }

    /// Diagnostics only: slot vsync associated with the most recently acquired
    /// drawable, excluding the production compositor prediction offset.
    #[cfg(feature = "diagnostics")]
    pub fn diagnostic_acquired_slot(&self) -> Duration {
        Duration::from_nanos(
            self.state
                .lock()
                .ok()
                .and_then(|state| {
                    state
                        .feedback
                        .first()
                        .map(|(_, feedback)| feedback.acquired_slot.load(Ordering::Acquire))
                })
                .unwrap_or(0),
        )
    }
    /// Drains on-screen presentation times (Metal host seconds) and drawable IDs
    /// captured by the opt-in diagnostics layer (also in release builds).
    /// A positive time means Metal reports the drawable was displayed, not merely
    /// submitted. Zero is a distinct not-displayed callback record.
    /// This process-wide probe is intended for the single-window demo.
    #[cfg(feature = "diagnostics")]
    pub fn diagnostic_presented_drawables(&self) -> Result<Vec<(u64, f64)>, Error> {
        self.drain_presented_drawables(None)
    }

    /// Drains Metal presentation callbacks for one window, including after it closes.
    /// Each record contains the drawable ID and its Metal host presentation time.
    /// A finite positive time means the drawable was displayed. Zero means it
    /// was not displayed. Enable collection with `with_presentation_diagnostics`.
    #[cfg(feature = "presentation-diagnostics")]
    pub fn diagnostic_presented_drawables_for_window(
        &self,
        window: WindowId,
    ) -> Result<Vec<(u64, f64)>, Error> {
        self.drain_presented_drawables(Some(window))
    }

    #[cfg(feature = "presentation-diagnostics")]
    fn drain_presented_drawables(
        &self,
        window: Option<WindowId>,
    ) -> Result<Vec<(u64, f64)>, Error> {
        let state = self.state.lock().map_err(|_| failure("control poisoned"))?;
        let mut result = Vec::new();
        for (id, feedback) in &state.feedback {
            if window.is_some_and(|window| window != *id) {
                continue;
            }
            let mut records = feedback
                .completed
                .lock()
                .map_err(|_| failure("presentation observation poisoned"))?;
            result.extend(records.drain(..).map(|(id, time, _slot)| (id, time)));
        }
        Ok(result)
    }

    /// Diagnostics only: schedule fullscreen toggle on the main thread.
    #[cfg(feature = "diagnostics")]
    pub fn diagnostic_toggle_fullscreen(&self) -> Result<(), Error> {
        for w in self.live_windows()? {
            w.lock()?.fullscreen = true;
            w.signal();
        }
        Ok(())
    }
    /// Current production compositor estimate, in host-clock seconds.
    #[cfg(feature = "diagnostics")]
    pub fn diagnostic_compositor_offset(&self) -> f64 {
        self.state
            .lock()
            .ok()
            .and_then(|state| {
                state
                    .feedback
                    .first()
                    .map(|(_, feedback)| feedback.offset().as_secs_f64())
            })
            .unwrap_or(0.0)
    }
    /// Queues orderly event-loop exit asynchronously from any thread. The main
    /// thread processes earlier operations before shutting down all windows and
    /// canceling later operations. Calls are harmless when no run is active or
    /// the queue is already closed.
    pub fn request_exit(&self) -> Result<(), Error> {
        let dispatcher = self
            .state
            .lock()
            .map_err(|_| failure("control poisoned"))?
            .dispatcher
            .clone();
        let Some(dispatcher) = dispatcher else {
            return Ok(());
        };
        dispatcher
            .dispatch(|context| {
                if let Err(error) = context.request_exit() {
                    tracing::warn!(%error, "macOS control could not request exit");
                }
            })
            .or_else(|error| {
                if dispatcher.is_open() {
                    Err(error)
                } else {
                    Ok(())
                }
            })
    }
    /// Diagnostics only: posts one pointer move through AppKit from a worker thread.
    /// Waits up to five seconds for delivery and returns the capture timestamp
    /// delivered to core on the backend clock. Capture precedes the command;
    /// it includes in-process command and AppKit queue delay, but bypasses HID
    /// and WindowServer input. Calling on the main thread returns an error.
    #[cfg(feature = "diagnostics")]
    pub fn diagnostic_post_pointer(&self, position: Point) -> Result<Duration, Error> {
        if MainThreadMarker::new().is_some() {
            return Err(failure("diagnostic input posting requires a worker thread"));
        }
        let capture = native_time();
        let (delivered, receipt) = std::sync::mpsc::sync_channel(1);
        {
            let windows = self.live_windows()?;
            let [w] = windows.as_slice() else {
                return Err(failure("diagnostics require exactly one window"));
            };
            {
                let mut q = w.lock()?;
                if !q.is_live() {
                    return Err(Error::WindowDestroyed);
                }
                let number = q.next_input_number;
                q.next_input_number = number
                    .checked_sub(1)
                    .ok_or_else(|| failure("diagnostic input number exhausted"))?;
                q.input_check.push_back(DiagnosticInput {
                    number,
                    position,
                    capture,
                    delivered,
                });
            }
            w.signal();
        }
        receipt
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| failure("AppKit did not deliver diagnostic input within 5s"))?
            .ok_or_else(|| failure("AppKit could not create diagnostic input"))
    }

    /// Diagnostics only: backend host clock; callable from any thread.
    #[cfg(feature = "diagnostics")]
    pub fn diagnostic_now(&self) -> Duration {
        native_time()
    }

    /// Diagnostics only: process user plus system CPU time, from any thread.
    #[cfg(feature = "diagnostics")]
    pub fn diagnostic_cpu_time(&self) -> Result<Duration, Error> {
        let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
        // SAFETY: getrusage writes a complete rusage to a correctly aligned
        // writable pointer on success; RUSAGE_SELF includes all process threads.
        let result = unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) };
        if result != 0 {
            return Err(failure("getrusage(RUSAGE_SELF) failed"));
        }
        // SAFETY: successful getrusage initialized the entire struct above.
        let usage = unsafe { usage.assume_init() };
        let total = usage.ru_utime.tv_sec as f64
            + f64::from(usage.ru_utime.tv_usec) / 1e6
            + usage.ru_stime.tv_sec as f64
            + f64::from(usage.ru_stime.tv_usec) / 1e6;
        Duration::try_from_secs_f64(total).map_err(|_| failure("invalid process CPU time"))
    }
    /// Total display-link frame events delivered in this run.
    pub fn frame_events(&self) -> Result<u64, Error> {
        Ok(self.frames.load(Ordering::Relaxed))
    }
}

#[cfg(test)]
#[path = "control_tests.rs"]
mod tests;
