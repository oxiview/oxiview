//! Cross-thread controls for deterministic event replay and virtual time. Each
//! injected event and its capture timestamp are published under the backend mutex.

use super::{
    Counters, Driver, DriverError, Lifecycle, ResizeOutcome, Result, State, WaitKind, live,
    next_vsync, resize, window, window_and_clipboard,
};
use oxiview_base::{Clock, Point};
use oxiview_platform::*;
use std::{path::PathBuf, time::Duration};

/// Physical key transition supported by the headless driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    /// Initial key press.
    Press,
    /// Repeated press while the key remains held.
    Repeat,
    /// Key release.
    Release,
}

/// Scroll displacement in logical window points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollDelta {
    /// Horizontal distance, positive to the right.
    pub x: f64,
    /// Vertical distance, positive downward.
    pub y: f64,
}

/// One keyboard transition to inject through the headless driver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyTransition {
    /// Layout-independent key position.
    pub code: KeyCode,
    /// Shortcut identity in the keyboard layout.
    pub logical: LogicalKey,
    /// Modifiers held at capture.
    pub modifiers: KeyModifiers,
    /// True for a press, false for a release.
    pub pressed: bool,
    /// True only for repeated key presses.
    pub repeat: bool,
    /// Capture time, or None to capture the current virtual time.
    pub timestamp: Option<Duration>,
}

impl Driver {
    /// Last published logical rectangle, in top-left window coordinates.
    pub fn underlay_rect(&self, id: WindowId) -> Result<Option<oxiview_base::Rect>> {
        Ok(window(&mut *self.shared.lock()?, id)?.underlay_rect)
    }

    /// Returns the last requested cursor for this window. Destroyed windows report the default.
    pub fn pointer_cursor(&self, id: WindowId) -> Result<PointerCursor> {
        let mut state = self.shared.lock()?;
        Ok(window(&mut state, id)?.pointer_cursor)
    }

    /// Counts cursor commands received for this window, including repeated values.
    pub fn pointer_cursor_commands(&self, id: WindowId) -> Result<u64> {
        let mut state = self.shared.lock()?;
        Ok(window(&mut state, id)?.pointer_cursor_commands)
    }

    /// Reads virtual time, reporting poison explicitly.
    pub fn now(&self) -> Result<Duration> {
        Ok(self.shared.lock()?.clock.now())
    }
    /// Advances by a duration; overflow and backwards movement are errors.
    pub fn advance_by(&self, duration: Duration) -> Result<()> {
        let mut state = self.shared.lock()?;
        let target = state
            .clock
            .now()
            .checked_add(duration)
            .ok_or(DriverError::Invalid("clock overflow"))?;
        self.advance(&mut state, target)
    }
    /// Advances to an absolute instant, delivering armed frames and expiring resizes.
    pub fn advance_to(&self, target: Duration) -> Result<()> {
        self.advance(&mut *self.shared.lock()?, target)
    }
    fn advance(&self, state: &mut State, target: Duration) -> Result<()> {
        let _batch = tracing::debug_span!("platform.event_batch").entered();
        if target < state.clock.now() {
            return Err(DriverError::Invalid("clock cannot move backwards"));
        }
        state.clock.set(target);
        for w in &mut state.windows {
            if !w.is_live() {
                continue;
            }
            w.advance_frames(target, state.interval);
            for r in &mut w.resizes {
                if r.outcome.is_none() && r.deadline <= target {
                    r.outcome = Some(ResizeOutcome::TimedOut);
                    w.counters.resize_timeouts += 1;
                    tracing::warn!(window = ?w.id, token = ?r.token, timeout = ?w.timeout, "headless resize timed out");
                }
            }
        }
        self.shared.changed.notify_all();
        Ok(())
    }
    pub(super) fn inject(
        &self,
        id: WindowId,
        make: impl FnOnce(Duration) -> WindowEvent,
    ) -> Result<()> {
        let mut state = self.shared.lock()?;
        let now = state.clock.now();
        let w = window(&mut state, id)?;
        live(w)?;
        w.enqueue(make(now));
        self.shared.changed.notify_all();
        Ok(())
    }
    /// Injects pointer motion; None captures the current virtual time.
    pub fn pointer_moved(
        &self,
        id: WindowId,
        position: Point,
        timestamp: Option<Duration>,
    ) -> Result<()> {
        self.inject(id, |now| WindowEvent::PointerMoved {
            position,
            timestamp: timestamp.unwrap_or(now),
        })
    }
    /// Injects a pointer button transition in FIFO order.
    pub fn pointer_button(
        &self,
        id: WindowId,
        button: PointerButton,
        pressed: bool,
        position: Point,
        timestamp: Option<Duration>,
    ) -> Result<()> {
        self.inject(id, |now| WindowEvent::PointerButton {
            button,
            pressed,
            position,
            timestamp: timestamp.unwrap_or(now),
        })
    }
    /// Injects a content-area pointer exit without canceling capture in the backend.
    pub fn pointer_left(&self, id: WindowId, timestamp: Option<Duration>) -> Result<()> {
        self.inject(id, |now| WindowEvent::PointerLeft {
            timestamp: timestamp.unwrap_or(now),
        })
    }
    /// Injects a wheel event. Positive distances scroll right and down.
    pub fn wheel(
        &self,
        id: WindowId,
        position: Point,
        delta_x: f64,
        delta_y: f64,
        timestamp: Option<Duration>,
    ) -> Result<()> {
        if ![position.x(), position.y(), delta_x, delta_y]
            .into_iter()
            .all(f64::is_finite)
        {
            return Err(DriverError::Invalid("non-finite wheel coordinates"));
        }
        self.inject(id, |now| WindowEvent::Wheel {
            position,
            delta_x,
            delta_y,
            timestamp: timestamp.unwrap_or(now),
        })
    }
    /// Injects one scroll phase at a position in logical window points.
    /// Capture uses the backend's monotonic virtual clock when no timestamp is supplied.
    ///
    /// # Errors
    /// Returns an error if a coordinate is nonfinite, the window is unknown or destroyed,
    /// or shared state is poisoned.
    pub fn scroll(
        &self,
        id: WindowId,
        position: Point,
        delta: ScrollDelta,
        phase: ScrollPhase,
        timestamp: Option<Duration>,
    ) -> Result<()> {
        let ScrollDelta {
            x: delta_x,
            y: delta_y,
        } = delta;
        if ![position.x(), position.y(), delta_x, delta_y]
            .into_iter()
            .all(f64::is_finite)
        {
            return Err(DriverError::Invalid("non-finite scroll coordinates"));
        }
        self.inject(id, |now| WindowEvent::Scroll {
            position,
            delta_x,
            delta_y,
            phase,
            timestamp: timestamp.unwrap_or(now),
        })
    }
    /// Injects an explicit text event, including stale sessions, revisions, or
    /// invalid replacements used to exercise the editor's rejection paths.
    pub fn text_input(&self, id: WindowId, event: TextInputEvent) -> Result<()> {
        self.inject(id, |_| WindowEvent::TextInput(event))
    }
    /// Reads the latest text input snapshot published by the window thread.
    pub fn text_input_snapshot(&self, id: WindowId) -> Result<Option<TextInputSnapshot>> {
        let mut state = self.shared.lock()?;
        let w = window(&mut state, id)?;
        live(w)?;
        Ok(w.text_input.clone())
    }
    /// Reads the latest non-editor edit menu state published by the window thread.
    pub fn edit_menu_state(&self, id: WindowId) -> Result<EditMenuState> {
        let mut state = self.shared.lock()?;
        let w = window(&mut state, id)?;
        live(w)?;
        Ok(w.edit_menu_state)
    }
    /// Injects a semantic edit action as if triggered by a native Edit menu item.
    pub fn edit_action(&self, id: WindowId, action: EditAction) -> Result<()> {
        self.inject(id, |timestamp| WindowEvent::EditAction {
            action,
            timestamp,
        })
    }
    /// Reads unfinished clipboard requests in arrival order.
    pub fn clipboard_requests(&self, id: WindowId) -> Result<Vec<ClipboardRequest>> {
        let mut state = self.shared.lock()?;
        let w = window(&mut state, id)?;
        live(w)?;
        Ok(w.clipboard_requests.clone())
    }
    /// Completes a pending clipboard request with injected contents or a failure.
    /// A successful write replaces the event loop's clipboard with plain text.
    pub fn clipboard_reply(
        &self,
        id: WindowId,
        request: RequestId,
        result: std::result::Result<ClipboardResponse, String>,
    ) -> Result<()> {
        let mut state = self.shared.lock()?;
        let (w, clipboard) = window_and_clipboard(&mut state, id)?;
        live(w)?;
        let index = w
            .clipboard_requests
            .iter()
            .position(|pending| pending.id() == request)
            .ok_or(DriverError::Invalid("unknown clipboard request"))?;
        if let (ClipboardRequest::Write { text, .. }, Ok(ClipboardResponse::Written)) =
            (w.clipboard_requests.remove(index), &result)
        {
            *clipboard = ClipboardContents {
                text: Some(text),
                png: None,
            };
        }
        w.enqueue(WindowEvent::Clipboard {
            id: request,
            result,
        });
        self.shared.changed.notify_all();
        Ok(())
    }
    /// Reads unfinished file panel requests in arrival order.
    pub fn file_panel_requests(&self, id: WindowId) -> Result<Vec<FilePanelRequest>> {
        let mut state = self.shared.lock()?;
        let w = window(&mut state, id)?;
        live(w)?;
        Ok(w.file_panel_requests.clone())
    }
    /// Completes a pending panel with a selected path, cancellation, or failure.
    pub fn file_panel_reply(
        &self,
        id: WindowId,
        request: RequestId,
        result: std::result::Result<Option<PathBuf>, String>,
    ) -> Result<()> {
        let mut state = self.shared.lock()?;
        let w = window(&mut state, id)?;
        live(w)?;
        let index = w
            .file_panel_requests
            .iter()
            .position(|pending| pending.id == request)
            .ok_or(DriverError::Invalid("unknown file panel request"))?;
        w.file_panel_requests.remove(index);
        w.enqueue(WindowEvent::FilePanel {
            id: request,
            result,
        });
        self.shared.changed.notify_all();
        Ok(())
    }
    /// Injects a window activation change in FIFO order.
    pub fn activation_changed(
        &self,
        id: WindowId,
        active: bool,
        timestamp: Option<Duration>,
    ) -> Result<()> {
        self.inject(id, |now| WindowEvent::ActivationChanged {
            active,
            timestamp: timestamp.unwrap_or(now),
        })
    }
    /// Injects a visibility change without changing virtual presentation policy.
    pub fn visibility_changed(
        &self,
        id: WindowId,
        visible: bool,
        timestamp: Option<Duration>,
    ) -> Result<()> {
        self.inject(id, |now| WindowEvent::VisibilityChanged {
            visible,
            timestamp: timestamp.unwrap_or(now),
        })
    }
    /// Injects an interruption without synthesizing a button release.
    pub fn pointer_interrupted(&self, id: WindowId, timestamp: Option<Duration>) -> Result<()> {
        self.inject(id, |now| WindowEvent::PointerInterrupted {
            timestamp: timestamp.unwrap_or(now),
        })
    }
    /// Injects a key transition with an unshifted US logical identity and no modifiers.
    /// With no timestamp, capture uses the current monotonic virtual time.
    ///
    /// # Errors
    /// Returns an error if the window is unknown or destroyed, or shared state is poisoned.
    pub fn key(
        &self,
        id: WindowId,
        code: KeyCode,
        action: KeyAction,
        timestamp: Option<Duration>,
    ) -> Result<()> {
        let (pressed, repeat) = match action {
            KeyAction::Press => (true, false),
            KeyAction::Repeat => (true, true),
            KeyAction::Release => (false, false),
        };
        self.key_transition(
            id,
            KeyTransition {
                code,
                logical: code.us_logical_key(),
                modifiers: KeyModifiers::default(),
                pressed,
                repeat,
                timestamp,
            },
        )
    }
    /// Injects a key transition in FIFO order with the supplied logical identity
    /// and modifiers.
    pub fn key_transition(&self, id: WindowId, transition: KeyTransition) -> Result<()> {
        self.inject(id, |now| WindowEvent::Key {
            code: transition.code,
            logical: transition.logical,
            modifiers: transition.modifiers,
            pressed: transition.pressed,
            repeat: transition.repeat,
            timestamp: transition.timestamp.unwrap_or(now),
        })
    }
    /// Queues a preference snapshot in FIFO order, including duplicate snapshots.
    /// This may be called before the initial resize is published.
    pub fn preferences_changed(&self, id: WindowId, preferences: SystemPreferences) -> Result<()> {
        self.inject(id, |_| WindowEvent::PreferencesChanged { preferences })
    }
    /// Requests system repaint without arming a frame.
    pub fn request_redraw(&self, id: WindowId) -> Result<()> {
        self.inject(id, |_| WindowEvent::RedrawRequested)
    }
    /// Delivers user close intent without destroying the window.
    pub fn request_user_close(&self, id: WindowId) -> Result<()> {
        self.inject(id, |_| WindowEvent::CloseRequested)
    }
    /// Changes physical size and scale. A changed scale precedes Resized.
    /// Initial resize publication must have completed before calling this method.
    pub fn resize(&self, id: WindowId, size: PhysicalSize, scale: f64) -> Result<ResizeToken> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err(DriverError::Invalid("invalid scale factor"));
        }
        let mut state = self.shared.lock()?;
        if !state.initialized {
            return Err(DriverError::Invalid("initialization has not returned"));
        }
        let now = state.clock.now();
        let interval = state.interval;
        next_vsync(now, interval)?;
        let w = window(&mut state, id)?;
        live(w)?;
        if w.lifecycle == Lifecycle::AwaitingInitialResize {
            return Err(DriverError::Invalid(
                "initial resize has not been published",
            ));
        }
        now.checked_add(w.timeout)
            .ok_or(DriverError::Invalid("resize deadline overflow"))?;
        if w.scale != scale {
            w.enqueue(WindowEvent::ScaleFactorChanged {
                scale_factor: scale,
            });
        }
        w.size = size;
        w.scale = scale;
        let token = resize(w, now, interval)?;
        self.shared.changed.notify_all();
        Ok(token)
    }
    /// Returns a transaction's current outcome, or None while pending.
    pub fn resize_outcome(
        &self,
        id: WindowId,
        token: ResizeToken,
    ) -> Result<Option<ResizeOutcome>> {
        let mut state = self.shared.lock()?;
        window(&mut state, id)?
            .resizes
            .iter()
            .find(|r| r.token == token)
            .map(|r| r.outcome)
            .ok_or(Error::InvalidResizeToken.into())
    }
    /// Blocks the calling main/controlling thread until acknowledgement,
    /// supersession, or virtual timeout; releases the mutex while sleeping.
    pub fn wait_resize(&self, id: WindowId, token: ResizeToken) -> Result<ResizeOutcome> {
        let mut state = self.shared.lock()?;
        let mut registered = false;
        let outcome = loop {
            let w = window(&mut state, id)?;
            let r = w
                .resizes
                .iter()
                .find(|r| r.token == token)
                .ok_or(Error::InvalidResizeToken)?;
            if let Some(outcome) = r.outcome {
                break outcome;
            }
            if !registered {
                w.resize_waiters += 1;
                registered = true;
                self.shared.changed.notify_all();
            }
            state = self.shared.wait(state)?;
        };
        if registered {
            window(&mut state, id)?.resize_waiters -= 1;
        }
        Ok(outcome)
    }
    /// Reads cumulative counters even after window destruction.
    pub fn counters(&self, id: WindowId) -> Result<Counters> {
        Ok(window(&mut *self.shared.lock()?, id)?.counters)
    }
    /// Deterministic handshake: waits until the specified operation is blocked.
    /// Call before injecting its release; there is deliberately no wall-clock timeout.
    pub fn wait_until_blocked(&self, id: WindowId, kind: WaitKind) -> Result<()> {
        let mut state = self.shared.lock()?;
        loop {
            let w = window(&mut state, id)?;
            let count = match kind {
                WaitKind::Event => w.event_waiters,
                WaitKind::Resize => w.resize_waiters,
            };
            if count > 0 {
                return Ok(());
            }
            live(w)?;
            state = self.shared.wait(state)?;
        }
    }
    /// Deterministic handshake: waits until the window's event queue is empty, no wake
    /// is pending, and the endpoint is sleeping in an event wait.
    pub fn wait_until_idle(&self, id: WindowId) -> Result<()> {
        let mut state = self.shared.lock()?;
        loop {
            let w = window(&mut state, id)?;
            if w.event_waiters > 0 && w.events.is_empty() && !w.wake {
                return Ok(());
            }
            live(w)?;
            state = self.shared.wait(state)?;
        }
    }
}
