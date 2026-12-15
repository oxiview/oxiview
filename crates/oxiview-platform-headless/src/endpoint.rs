//! Headless window endpoints and cross-thread wake handles. Endpoint waits run on
//! the window thread, and the shared mutex keeps readiness and destruction atomic.

use super::{
    Lifecycle, ResizeOutcome, Result, Shared, capabilities, destroy, live, next_vsync, window,
    window_and_clipboard,
};
use crate::desktop;
use oxiview_base::{Clock, NativeSurfaceHandle};
use oxiview_platform::*;
use std::{marker::PhantomData, rc::Rc, sync::Arc, time::Duration};

pub(super) struct Main {
    pub(super) shared: Arc<Shared>,
    pub(super) id: WindowId,
    pub(super) affinity: PhantomData<Rc<()>>,
}
fn close(shared: &Shared, id: WindowId) -> Result<()> {
    let mut state = shared.lock()?;
    destroy(window(&mut state, id)?);
    shared.changed.notify_all();
    Ok(())
}
impl MainThreadWindow for Main {
    fn id(&self) -> WindowId {
        self.id
    }
    fn request_close(&mut self) -> std::result::Result<(), Error> {
        Ok(close(&self.shared, self.id)?)
    }
}
pub(super) struct Endpoint {
    pub(super) shared: Arc<Shared>,
    pub(super) id: WindowId,
    pub(super) initial_preferences: SystemPreferences,
}
impl Endpoint {
    fn receive(
        &mut self,
        blocking: bool,
        deadline: Option<Duration>,
    ) -> Result<Option<WindowEvent>> {
        let mut state = self.shared.lock()?;
        let mut registered = false;
        let result = loop {
            let now = state.clock.now();
            let refresh_interval = state.interval;
            let w = window(&mut state, self.id)?;
            if let Some(event) = w.events.pop_front() {
                let event = match event {
                    super::QueuedEvent::Requested(event) => event,
                    super::QueuedEvent::AutomaticFrame(predicted_presentation_timestamp) => {
                        WindowEvent::Frame {
                            predicted_presentation_timestamp,
                            refresh_interval,
                        }
                    }
                };
                if event == WindowEvent::Wake {
                    w.wake = false;
                }
                break Ok(Some(event));
            }
            if let Err(error) = live(w) {
                break Err(error);
            }
            if !blocking || deadline.is_some_and(|d| now >= d) {
                break Ok(None);
            }
            if !registered {
                w.event_waiters += 1;
                registered = true;
                self.shared.changed.notify_all();
            }
            state = self.shared.wait(state)?;
        };
        if registered {
            window(&mut state, self.id)?.event_waiters -= 1;
        }
        result
    }
}
impl Drop for Endpoint {
    fn drop(&mut self) {
        let mut notifier = None;
        if let Ok(mut state) = self.shared.lock() {
            if let Ok(w) = window(&mut state, self.id) {
                destroy(w);
                w.lifecycle = Lifecycle::Detached;
                notifier = w.event_notifier.take();
            }
            self.shared.changed.notify_all();
        }
        drop(notifier);
    }
}
struct HeadlessClock(Arc<Shared>);

impl Clock for HeadlessClock {
    fn now(&self) -> Duration {
        match self.0.state.lock() {
            Ok(state) => state.clock.now(),
            Err(poison) => poison.into_inner().clock.now(),
        }
    }
}

impl WindowEndpoint for Endpoint {
    fn id(&self) -> WindowId {
        self.id
    }
    fn capabilities(&self) -> Capabilities {
        capabilities()
    }
    fn editor_capabilities(&self) -> EditorCapabilities {
        EditorCapabilities::all()
    }
    fn preferences(&self) -> SystemPreferences {
        self.initial_preferences
    }
    fn now(&self) -> Duration {
        match self.shared.state.lock() {
            Ok(state) => state.clock.now(),
            Err(poison) => poison.into_inner().clock.now(),
        }
    }
    fn clock(&self) -> Option<Arc<dyn Clock + Send + Sync>> {
        Some(Arc::new(HeadlessClock(Arc::clone(&self.shared))))
    }
    fn wait_event(&mut self) -> std::result::Result<WindowEvent, Error> {
        self.receive(true, None)?.ok_or(Error::EventChannelClosed)
    }
    fn wait_event_until(
        &mut self,
        deadline: Duration,
    ) -> std::result::Result<Option<WindowEvent>, Error> {
        Ok(self.receive(true, Some(deadline))?)
    }
    fn poll_event(&mut self) -> std::result::Result<Option<WindowEvent>, Error> {
        Ok(self.receive(false, None)?)
    }
    fn set_event_notifier(
        &mut self,
        notify: Arc<dyn Fn() + Send + Sync>,
    ) -> std::result::Result<(), Error> {
        let previous = {
            let mut state = self.shared.lock()?;
            window(&mut state, self.id)?
                .event_notifier
                .replace(notify.clone())
        };
        notify();
        drop(previous);
        Ok(())
    }
    fn deadline_timeout(&self, _deadline: Duration) -> Option<Duration> {
        None
    }
    fn waker(&self) -> WindowWaker {
        WindowWaker::new(Arc::new(Wake {
            shared: self.shared.clone(),
            id: self.id,
        }))
    }
    fn request_frame(&mut self) -> std::result::Result<(), Error> {
        let mut state = self.shared.lock()?;
        let now = state.clock.now();
        let interval = state.interval;
        let w = window(&mut state, self.id)?;
        live(w)?;
        if w.frame.is_none() {
            w.frame = Some(next_vsync(now, interval)?);
        }
        Ok(())
    }
    fn set_frame_policy(&mut self, policy: FramePolicy) -> std::result::Result<(), Error> {
        let mut state = self.shared.lock()?;
        let now = state.clock.now();
        let interval = state.interval;
        let w = window(&mut state, self.id)?;
        live(w)?;
        if policy == w.frame_policy {
            return Ok(());
        }
        if policy.is_continuous() {
            if w.continuous_vsync.is_none() {
                w.continuous_vsync = Some(next_vsync(now, interval)?);
            }
        } else {
            w.continuous_vsync = None;
            w.events
                .retain(|event| matches!(event, super::QueuedEvent::Requested(_)));
        }
        w.frame_policy = policy;
        w.notify_events();
        self.shared.changed.notify_all();
        Ok(())
    }
    fn acknowledge_resize(&mut self, token: ResizeToken) -> std::result::Result<(), Error> {
        let mut state = self.shared.lock()?;
        let w = window(&mut state, self.id)?;
        let transaction = w
            .resizes
            .iter_mut()
            .find(|r| r.token == token && r.outcome.is_none())
            .ok_or(Error::InvalidResizeToken)?;
        transaction.outcome = Some(ResizeOutcome::Acknowledged);
        w.counters.resize_acknowledgements += 1;
        self.shared.changed.notify_all();
        Ok(())
    }
    fn native_surface_handle(&mut self) -> std::result::Result<Option<NativeSurfaceHandle>, Error> {
        let mut state = self.shared.lock()?;
        live(window(&mut state, self.id)?)?;
        Ok(None)
    }
    fn underlay_surface_handle(
        &mut self,
    ) -> std::result::Result<Option<NativeSurfaceHandle>, Error> {
        self.native_surface_handle()
    }
    fn set_native_child_views(
        &mut self,
        views: &NativeChildViews,
    ) -> std::result::Result<(), Error> {
        let mut state = self.shared.lock()?;
        let w = window(&mut state, self.id)?;
        live(w)?;
        w.native_views = views
            .placements
            .iter()
            .map(|p| super::NativeChildViewState::from_placement(p, views.focused))
            .collect();
        Ok(())
    }
    fn set_underlay_rect(
        &mut self,
        rect: Option<oxiview_base::Rect>,
    ) -> std::result::Result<(), Error> {
        let mut state = self.shared.lock()?;
        let w = window(&mut state, self.id)?;
        live(w)?;
        w.underlay_rect = rect;
        w.counters.underlay_rect_updates += 1;
        Ok(())
    }
    fn flush_platform(&mut self, commands: Vec<PlatformCommand>) -> std::result::Result<(), Error> {
        if commands.is_empty() {
            return Ok(());
        }
        if commands.iter().any(|command| {
            matches!(command, PlatformCommand::TextInput(Some(snapshot)) if !snapshot.is_valid())
        }) {
            return Err(Error::OperationFailed("invalid text input snapshot".into()));
        }
        let mut state = self.shared.lock()?;
        let (w, clipboard) = window_and_clipboard(&mut state, self.id)?;
        live(w)?;
        for command in commands {
            match command {
                PlatformCommand::TextInput(snapshot) => {
                    w.text_input = snapshot;
                }
                PlatformCommand::EditMenuState(menu_state) => {
                    w.edit_menu_state = menu_state;
                }
                PlatformCommand::Clipboard(request) => {
                    let _clipboard =
                        tracing::debug_span!("platform.clipboard", window_id = self.id.as_u64())
                            .entered();
                    w.clipboard_requests.push(request);
                }
                PlatformCommand::FilePanel(request) => desktop::apply_file_panel(w, request),
                PlatformCommand::Desktop(request) => desktop::apply(w, clipboard, request),
                PlatformCommand::SetPointerCursor(cursor) => {
                    w.pointer_cursor = cursor;
                    w.pointer_cursor_commands = w.pointer_cursor_commands.saturating_add(1);
                }
                PlatformCommand::Close => {
                    destroy(w);
                    break;
                }
                _ => {
                    return Err(Error::OperationFailed(
                        "platform editor command is unsupported".into(),
                    ));
                }
            }
        }
        self.shared.changed.notify_all();
        Ok(())
    }
    fn request_close(&mut self) -> std::result::Result<(), Error> {
        Ok(close(&self.shared, self.id)?)
    }
}
struct Wake {
    shared: Arc<Shared>,
    id: WindowId,
}
impl WindowWake for Wake {
    fn presentation_ready(&self) -> std::result::Result<(), Error> {
        let mut state = self.shared.lock()?;
        let w = window(&mut state, self.id)?;
        live(w)?;
        w.enqueue(WindowEvent::PresentationReady);
        self.shared.changed.notify_all();
        Ok(())
    }
    fn wake(&self) -> std::result::Result<(), Error> {
        let mut state = self.shared.lock()?;
        let w = window(&mut state, self.id)?;
        live(w)?;
        if !w.wake {
            w.wake = true;
            w.enqueue(WindowEvent::Wake);
        }
        self.shared.changed.notify_all();
        Ok(())
    }
}
