//! Single-canvas event queue. The endpoint holds owned messages and a numeric
//! window identity. Browser objects stay on their originating event loop.

mod editor;
mod input;
use oxiview_base::{Clock, NativeSurfaceHandle};
use oxiview_platform::*;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

#[derive(Default)]
struct State {
    queue: VecDeque<WindowEvent>,
    snapshot: Option<TextInputSnapshot>,
    commands: Vec<String>,
    policy: FramePolicy,
    resize: Option<ResizeToken>,
    next_resize: u64,
    next_input: u64,
    acknowledged: u64,
    waits: usize,
    armed: bool,
    closed: bool,
    wake_pending: bool,
}

/// The event-loop side of a single browser window.
#[derive(Clone)]
pub struct BrowserPort {
    id: WindowId,
    inner: Arc<Mutex<State>>,
}

struct Endpoint(BrowserPort);

/// Schedule a local callback without invoking the window task recursively.
pub fn notify(id: WindowId) {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window()
        && let Ok(event) = web_sys::Event::new(&format!("oxiview-wake-{}", id.as_u64()))
    {
        let _ = window.dispatch_event(&event);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id;
}

struct BrowserClock;
impl Clock for BrowserClock {
    fn now(&self) -> Duration {
        #[cfg(target_arch = "wasm32")]
        if let Some(clock) = web_sys::window().and_then(|w| w.performance()) {
            return millis(clock.now());
        }
        Duration::ZERO
    }
}

fn millis(value: f64) -> Duration {
    Duration::try_from_secs_f64(value / 1000.).unwrap_or_default()
}

impl BrowserPort {
    /// Creates one local queue with an independently owned window endpoint.
    #[must_use]
    pub fn pair(id: WindowId) -> (Self, Box<dyn WindowEndpoint>) {
        let port = Self {
            id,
            inner: Arc::default(),
        };
        (port.clone(), Box::new(Endpoint(port)))
    }
    fn lock(&self) -> MutexGuard<'_, State> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    /// Enqueues an owned event on the browser thread.
    /// # Errors
    /// Returns an error when the window has already closed.
    pub fn push(&self, event: WindowEvent) -> Result<(), Error> {
        let mut state = self.lock();
        if state.closed {
            return Err(Error::WindowDestroyed);
        }
        state.queue.push_back(event);
        Ok(())
    }
    /// Sends a single animation-frame opportunity or configures a new extent
    /// in physical pixels. Times are monotonic milliseconds since navigation.
    /// # Errors
    /// Rejects invalid scale and refresh intervals or a retired session.
    pub fn frame(
        &self,
        resize: Option<(PhysicalSize, f64)>,
        time: f64,
        interval: f64,
    ) -> Result<(), Error> {
        let mut s = self.lock();
        if s.closed {
            return Err(Error::WindowDestroyed);
        }
        let refresh_interval = millis(interval);
        let predicted_presentation_timestamp = millis(time);
        if refresh_interval.is_zero() || !time.is_finite() {
            return Err(Error::OperationFailed("invalid frame clock".into()));
        }
        let event = if let Some((physical_size, scale_factor)) = resize {
            if !(scale_factor.is_finite() && scale_factor > 0.) {
                return Err(Error::OperationFailed("invalid display scale".into()));
            }
            s.next_resize += 1;
            let token = ResizeToken::new(self.id, s.next_resize);
            s.resize = Some(token);
            s.queue
                .push_back(WindowEvent::ScaleFactorChanged { scale_factor });
            WindowEvent::Resized {
                physical_size,
                scale_factor,
                token,
                display_sync: true,
                predicted_presentation_timestamp,
                refresh_interval,
            }
        } else {
            WindowEvent::Frame {
                predicted_presentation_timestamp,
                refresh_interval,
            }
        };
        s.armed = false;
        s.queue.push_back(event);
        Ok(())
    }
    /// Whether the host should arm one animation frame when visible.
    #[must_use]
    pub fn needs_frame(&self) -> bool {
        let s = self.lock();
        !s.closed && (s.armed || s.policy.is_continuous())
    }
    /// Number of attempted blocking waits and acknowledged resizes.
    #[must_use]
    pub fn counts(&self) -> (usize, u64) {
        let s = self.lock();
        (s.waits, s.acknowledged)
    }
    /// Drains ordered editor and cursor commands as JSON for the loader.
    #[must_use]
    pub fn commands(&self) -> String {
        let commands = std::mem::take(&mut self.lock().commands);
        format!("[{}]", commands.join(","))
    }
}

impl WindowWake for BrowserPort {
    fn wake(&self) -> Result<(), Error> {
        {
            let mut s = self.lock();
            if s.closed {
                return Err(Error::WindowDestroyed);
            }
            if s.wake_pending {
                return Ok(());
            }
            s.wake_pending = true;
            s.queue.push_back(WindowEvent::Wake);
        }
        notify(self.id);
        Ok(())
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.closed = true;
        state.queue.clear();
        state.commands.clear();
        state.snapshot = None;
    }
}

impl WindowEndpoint for Endpoint {
    fn id(&self) -> WindowId {
        self.0.id
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            frame_policies: vec![
                FramePolicyKind::OnDemand,
                FramePolicyKind::ContinuousWindow,
                FramePolicyKind::ContinuousLayer,
            ],
            native_surface: false,
            underlay_surface: false,
            native_child_views: false,
            system_preferences: vec![
                SystemPreference::Appearance,
                SystemPreference::ReducedMotion,
            ],
            desktop: DesktopCapabilities {
                pointer_cursor: true,
                ..Default::default()
            },
        }
    }
    fn editor_capabilities(&self) -> EditorCapabilities {
        let mut caps = EditorCapabilities::all();
        caps.file_panels = false;
        caps
    }
    fn now(&self) -> Duration {
        BrowserClock.now()
    }
    fn clock(&self) -> Option<Arc<dyn Clock + Send + Sync>> {
        Some(Arc::new(BrowserClock))
    }
    fn wait_event(&mut self) -> Result<WindowEvent, Error> {
        self.0.lock().waits += 1;
        Err(Error::OperationFailed("browser turns cannot block".into()))
    }
    fn wait_event_until(&mut self, _: Duration) -> Result<Option<WindowEvent>, Error> {
        self.wait_event().map(Some)
    }
    fn poll_event(&mut self) -> Result<Option<WindowEvent>, Error> {
        let mut s = self.0.lock();
        if s.closed {
            return Err(Error::WindowDestroyed);
        }
        let event = s.queue.pop_front();
        if matches!(event, Some(WindowEvent::Wake)) {
            s.wake_pending = false;
        }
        if matches!(event, Some(WindowEvent::Destroyed)) {
            s.closed = true;
        }
        Ok(event)
    }
    fn request_frame(&mut self) -> Result<(), Error> {
        self.0.lock().armed = true;
        Ok(())
    }
    fn set_frame_policy(&mut self, p: FramePolicy) -> Result<(), Error> {
        self.0.lock().policy = p;
        Ok(())
    }
    fn acknowledge_resize(&mut self, token: ResizeToken) -> Result<(), Error> {
        let mut s = self.0.lock();
        if s.resize != Some(token) {
            return Err(Error::InvalidResizeToken);
        }
        s.resize = None;
        s.acknowledged += 1;
        Ok(())
    }
    fn waker(&self) -> WindowWaker {
        WindowWaker::new(Arc::new(self.0.clone()))
    }
    fn native_surface_handle(&mut self) -> Result<Option<NativeSurfaceHandle>, Error> {
        Ok(None)
    }
    fn request_close(&mut self) -> Result<(), Error> {
        self.0.push(WindowEvent::Destroyed)
    }
    fn flush_platform(&mut self, commands: Vec<PlatformCommand>) -> Result<(), Error> {
        let mut s = self.0.lock();
        for cmd in commands {
            input::publish(&mut s, cmd)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wake_bursts_coalesce_and_rearm_after_delivery() -> Result<(), Error> {
        let (port, mut endpoint) = BrowserPort::pair(WindowId::new(1));
        let waker = endpoint.waker();
        for _ in 0..2 {
            for _ in 0..100 {
                waker.wake()?;
                endpoint.waker().wake()?;
                endpoint.request_frame()?;
            }
            assert_eq!(endpoint.poll_event()?, Some(WindowEvent::Wake));
            assert_eq!(endpoint.poll_event()?, None);
            assert!(port.needs_frame());
        }
        drop(endpoint);
        assert!(!port.needs_frame());
        assert!(matches!(waker.wake(), Err(Error::WindowDestroyed)));
        Ok(())
    }

    #[test]
    fn resize_rejects_superseded_and_duplicate_acknowledgements() -> Result<(), Error> {
        let (port, mut endpoint) = BrowserPort::pair(WindowId::new(2));
        endpoint.request_frame()?;
        for width in [55, 0] {
            let size = PhysicalSize { width, height: 22 };
            port.frame(Some((size, 1.25)), 10., 16.)?;
            assert!(!port.needs_frame());
        }
        let first = ResizeToken::new(endpoint.id(), 1);
        let latest = ResizeToken::new(endpoint.id(), 2);
        let stale = endpoint.acknowledge_resize(first);
        assert!(matches!(stale, Err(Error::InvalidResizeToken)));
        endpoint.acknowledge_resize(latest)?;
        let duplicate = endpoint.acknowledge_resize(latest);
        assert!(matches!(duplicate, Err(Error::InvalidResizeToken)));
        assert_eq!(port.counts(), (0, 1));
        Ok(())
    }

    #[test]
    fn endpoint_close_is_terminal_for_events_wakes_and_frames() -> Result<(), Error> {
        let (port, mut endpoint) = BrowserPort::pair(WindowId::new(3));
        let waker = endpoint.waker();
        endpoint.request_frame()?;
        endpoint.request_close()?;
        assert_eq!(endpoint.poll_event()?, Some(WindowEvent::Destroyed));
        assert!(!port.needs_frame());
        assert!(matches!(endpoint.poll_event(), Err(Error::WindowDestroyed)));
        assert!(matches!(waker.wake(), Err(Error::WindowDestroyed)));
        let frame = port.frame(None, 10., 16.);
        assert!(matches!(frame, Err(Error::WindowDestroyed)));
        Ok(())
    }

    #[test]
    fn blocking_waits_fail_without_consuming_queued_input() -> Result<(), Error> {
        let (port, mut endpoint) = BrowserPort::pair(WindowId::new(4));
        port.push(WindowEvent::RedrawRequested)?;
        let wait = endpoint.wait_event();
        let timed = endpoint.wait_event_until(Duration::ZERO);
        assert!(matches!(wait, Err(Error::OperationFailed(_))));
        assert!(matches!(timed, Err(Error::OperationFailed(_))));
        assert_eq!(endpoint.poll_event()?, Some(WindowEvent::RedrawRequested));
        assert_eq!(port.counts(), (2, 0));
        Ok(())
    }
}
