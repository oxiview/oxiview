//! Deterministic platform adapter whose creating thread runs the simulated main loop.
//! Driver calls advance a zero-origin virtual clock and serialize event and deadline
//! decisions with endpoint waits under one mutex. Each armed vsync request produces
//! at most one event at the first refresh boundary strictly after the request.

mod desktop;
mod driver;
mod native_views;
pub use native_views::NativeChildViewState;
mod endpoint;

pub use driver::{KeyAction, KeyTransition, ScrollDelta};

use endpoint::{Endpoint, Main};

use oxiview_base::{Clock, ManualClock};
use oxiview_platform::*;
use std::{
    collections::VecDeque,
    marker::PhantomData,
    rc::Rc,
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread::{self, ThreadId},
    time::Duration,
};

/// Failures on the unstable test-driver surface.
#[derive(Debug, thiserror::Error)]
pub enum DriverError {
    /// Shared state was poisoned.
    #[error("headless state lock poisoned")]
    Poisoned,
    /// Invalid clock, scale, identity, or exhausted counter.
    #[error("invalid headless operation: {0}")]
    Invalid(&'static str),
    /// Port operation failed.
    #[error(transparent)]
    Platform(#[from] Error),
}
type Result<T> = std::result::Result<T, DriverError>;

impl From<DriverError> for Error {
    fn from(value: DriverError) -> Self {
        match value {
            DriverError::Platform(error) => error,
            other => Self::OperationFailed(other.to_string()),
        }
    }
}

/// Final status of a resize transaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeOutcome {
    /// Presentation was acknowledged.
    Acknowledged,
    /// A newer resize or destruction replaced this transaction.
    Superseded,
    /// The virtual deadline elapsed.
    TimedOut,
}

/// Per-window cumulative counters, retained after destruction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    /// Logical underlay rectangle publications.
    pub underlay_rect_updates: u64,
    /// Frame events enqueued.
    pub frames: u64,
    /// Successful resize acknowledgements.
    pub resize_acknowledgements: u64,
    /// Virtual resize deadlines reached.
    pub resize_timeouts: u64,
}

/// Blocking operation observable by the driver's handshake.
#[derive(Clone, Copy, Debug)]
pub enum WaitKind {
    /// An endpoint is sleeping in either event wait.
    Event,
    /// A driver is sleeping waiting for a resize outcome.
    Resize,
}

struct Resize {
    token: ResizeToken,
    deadline: Duration,
    outcome: Option<ResizeOutcome>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lifecycle {
    AwaitingInitialResize,
    Open,
    Destroyed,
    Detached,
}

enum QueuedEvent {
    Requested(WindowEvent),
    AutomaticFrame(Duration),
}

struct Window {
    id: WindowId,
    size: PhysicalSize,
    scale: f64,
    timeout: Duration,
    events: VecDeque<QueuedEvent>,
    event_notifier: Option<Arc<dyn Fn() + Send + Sync>>,
    lifecycle: Lifecycle,
    resizes: Vec<Resize>,
    frame: Option<Duration>,
    continuous_vsync: Option<Duration>,
    frame_policy: FramePolicy,
    wake: bool,
    counters: Counters,
    event_waiters: usize,
    resize_waiters: usize,
    text_input: Option<TextInputSnapshot>,
    edit_menu_state: EditMenuState,
    pointer_cursor: PointerCursor,
    native_views: Vec<NativeChildViewState>,
    underlay_rect: Option<oxiview_base::Rect>,
    pointer_cursor_commands: u64,
    clipboard_requests: Vec<ClipboardRequest>,
    file_panel_requests: Vec<FilePanelRequest>,
    desktop: desktop::WindowDesktop,
}
impl Window {
    fn is_live(&self) -> bool {
        matches!(
            self.lifecycle,
            Lifecycle::AwaitingInitialResize | Lifecycle::Open
        )
    }

    fn advance_frames(&mut self, target: Duration, interval: Duration) {
        while let Some(boundary) = self.continuous_vsync.filter(|b| *b <= target) {
            self.queue_frame(boundary, interval);
            self.continuous_vsync = boundary.checked_add(interval);
        }
        if let Some(boundary) = self.frame.filter(|b| *b <= target) {
            self.queue_frame(boundary, interval);
        }
        self.notify_events();
    }

    fn queue_frame(&mut self, boundary: Duration, refresh_interval: Duration) {
        // A coalesced explicit request survives cancellation of automatic frames.
        let event = if self.frame == Some(boundary) {
            self.frame = None;
            QueuedEvent::Requested(WindowEvent::Frame {
                predicted_presentation_timestamp: boundary,
                refresh_interval,
            })
        } else {
            QueuedEvent::AutomaticFrame(boundary)
        };
        self.events.push_back(event);
        self.counters.frames = self.counters.frames.saturating_add(1);
    }

    fn enqueue(&mut self, event: WindowEvent) {
        self.events.push_back(QueuedEvent::Requested(event));
        self.notify_events();
    }

    fn notify_events(&self) {
        if let Some(notify) = &self.event_notifier {
            notify();
        }
    }
}
struct State {
    clock: ManualClock,
    interval: Duration,
    initial_preferences: SystemPreferences,
    windows: Vec<Window>,
    clipboard: ClipboardContents,
    initialized: bool,
    exiting: bool,
}
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}
impl Shared {
    fn lock(&self) -> Result<MutexGuard<'_, State>> {
        self.state.lock().map_err(|_| DriverError::Poisoned)
    }
    fn wait<'a>(&self, guard: MutexGuard<'a, State>) -> Result<MutexGuard<'a, State>> {
        self.changed.wait(guard).map_err(|_| DriverError::Poisoned)
    }
}
fn window(state: &mut State, id: WindowId) -> Result<&mut Window> {
    window_and_clipboard(state, id).map(|(w, _)| w)
}
fn window_and_clipboard(
    state: &mut State,
    id: WindowId,
) -> Result<(&mut Window, &mut ClipboardContents)> {
    let w = state
        .windows
        .iter_mut()
        .find(|w| w.id == id)
        .ok_or(DriverError::Invalid("unknown window"))?;
    Ok((w, &mut state.clipboard))
}
fn live(w: &Window) -> Result<()> {
    if w.is_live() {
        Ok(())
    } else {
        Err(Error::WindowDestroyed.into())
    }
}
fn capabilities() -> Capabilities {
    use SystemPreference::*;
    Capabilities {
        frame_policies: vec![
            FramePolicyKind::OnDemand,
            FramePolicyKind::ContinuousWindow,
            FramePolicyKind::ContinuousLayer,
        ],
        native_surface: false,
        native_child_views: false,
        underlay_surface: false,
        system_preferences: vec![
            Appearance,
            AccentColor,
            IncreasedContrast,
            ReducedMotion,
            TextScale,
        ],
        desktop: DesktopCapabilities::all(),
    }
}
fn destroy(w: &mut Window) {
    if w.is_live() {
        w.lifecycle = Lifecycle::Destroyed;
        w.frame = None;
        w.continuous_vsync = None;
        w.wake = false;
        w.events.clear();
        w.native_views.clear();
        w.text_input = None;
        w.edit_menu_state = EditMenuState::default();
        w.pointer_cursor = PointerCursor::default();
        w.clipboard_requests.clear();
        w.file_panel_requests.clear();
        w.desktop = desktop::WindowDesktop::default();
        w.enqueue(WindowEvent::Destroyed);
        for resize in &mut w.resizes {
            if resize.outcome.is_none() {
                resize.outcome = Some(ResizeOutcome::Superseded);
            }
        }
    }
}
fn next_vsync(now: Duration, interval: Duration) -> Result<Duration> {
    let delta = interval.as_nanos() - now.as_nanos() % interval.as_nanos();
    let seconds =
        u64::try_from(delta / 1_000_000_000).map_err(|_| DriverError::Invalid("vsync overflow"))?;
    now.checked_add(Duration::new(seconds, (delta % 1_000_000_000) as u32))
        .ok_or(DriverError::Invalid("vsync overflow"))
}
fn resize(w: &mut Window, now: Duration, interval: Duration) -> Result<ResizeToken> {
    let prediction = next_vsync(now, interval)?;
    let deadline = now
        .checked_add(w.timeout)
        .ok_or(DriverError::Invalid("resize deadline overflow"))?;
    let sequence = u64::try_from(w.resizes.len())
        .ok()
        .and_then(|n| n.checked_add(1))
        .ok_or(DriverError::Invalid("resize sequence exhausted"))?;
    let token = ResizeToken::new(w.id, sequence);
    for old in &mut w.resizes {
        if old.outcome.is_none() {
            old.outcome = Some(ResizeOutcome::Superseded);
        }
    }
    w.resizes.push(Resize {
        token,
        deadline,
        outcome: None,
    });
    w.enqueue(WindowEvent::Resized {
        display_sync: false,
        predicted_presentation_timestamp: prediction,
        refresh_interval: interval,
        physical_size: w.size,
        scale_factor: w.scale,
        token,
    });
    Ok(token)
}

/// Simulated main-thread event loop. Construct and run on the same thread.
pub struct HeadlessPlatform {
    shared: Arc<Shared>,
    owner: ThreadId,
    affinity: PhantomData<Rc<()>>,
}
/// Cloneable controller; can be used on the main thread or a controlling thread.
#[derive(Clone)]
pub struct Driver {
    shared: Arc<Shared>,
}
impl HeadlessPlatform {
    /// Creates a backend and controller with a nonzero virtual refresh interval
    /// and unavailable system preferences.
    pub fn new(refresh_interval: Duration) -> Result<(Self, Driver)> {
        Self::new_with_preferences(refresh_interval, SystemPreferences::default())
    }

    /// Creates a backend and controller with initial preferences for new windows.
    pub fn new_with_preferences(
        refresh_interval: Duration,
        initial_preferences: SystemPreferences,
    ) -> Result<(Self, Driver)> {
        if refresh_interval.is_zero() {
            return Err(DriverError::Invalid("zero refresh interval"));
        }
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                clock: ManualClock::default(),
                interval: refresh_interval,
                initial_preferences,
                windows: Vec::new(),
                clipboard: ClipboardContents::default(),
                initialized: false,
                exiting: false,
            }),
            changed: Condvar::new(),
        });
        Ok((
            Self {
                shared: shared.clone(),
                owner: thread::current().id(),
                affinity: PhantomData,
            },
            Driver { shared },
        ))
    }
}
impl Platform for HeadlessPlatform {
    fn run(
        self,
        initialize: impl FnOnce(&mut dyn EventLoopContext) -> std::result::Result<(), Error>,
    ) -> std::result::Result<(), Error> {
        if thread::current().id() != self.owner {
            return Err(Error::MainThreadRequired);
        }
        let shared = self.shared.clone();
        let mut context = Context {
            shared: self.shared.clone(),
            dispatch: EventLoopQueue::new(move || {
                // Serialize notification with the main thread's queue check and wait.
                let _state = shared.state.lock();
                shared.changed.notify_all();
            }),
        };
        let mut result = initialize(&mut context);
        loop {
            if result.is_err() {
                context.request_exit()?;
            }
            let mut state = self.shared.lock()?;
            state.initialized = true;
            if let Err(error) = publish_initial(&mut state) {
                result = Err(error.into());
                continue;
            }
            self.shared.changed.notify_all();
            let pending = loop {
                let pending = context.dispatch.take_pending();
                if !pending.is_empty() {
                    break pending;
                }
                if state
                    .windows
                    .iter()
                    .all(|w| w.lifecycle == Lifecycle::Detached)
                {
                    if context.dispatch.close_if_idle() {
                        return result;
                    }
                    continue;
                }
                state = self.shared.wait(state)?;
            };
            drop(state);
            for operation in pending {
                if !context.dispatch.is_open() {
                    break;
                }
                operation(&mut context);
            }
        }
    }
}
fn publish_initial(state: &mut State) -> Result<()> {
    let now = state.clock.now();
    for w in &mut state.windows {
        if w.lifecycle == Lifecycle::AwaitingInitialResize {
            resize(w, now, state.interval)?;
            w.lifecycle = Lifecycle::Open;
        }
    }
    Ok(())
}
struct Context {
    shared: Arc<Shared>,
    dispatch: EventLoopQueue,
}
impl EventLoopContext for Context {
    fn capabilities(&self) -> Capabilities {
        capabilities()
    }
    fn dispatcher(&self) -> std::result::Result<EventLoopDispatcher, Error> {
        Ok(self.dispatch.dispatcher())
    }
    fn create_window(
        &mut self,
        attributes: WindowAttributes,
    ) -> std::result::Result<CreatedWindow, Error> {
        let width = attributes.logical_size.width();
        let height = attributes.logical_size.height();
        if attributes.title.contains('\0')
            || !width.is_finite()
            || !height.is_finite()
            || width <= 0.0
            || height <= 0.0
            || width > f64::from(u32::MAX)
            || height > f64::from(u32::MAX)
            || attributes.resize_timeout.is_zero()
        {
            return Err(Error::InvalidWindowAttributes(
                "invalid title, size, or resize timeout".into(),
            ));
        }
        let mut state = self.shared.lock()?;
        if state.exiting {
            return Err(Error::OperationFailed("event loop exiting".into()));
        }
        state
            .clock
            .now()
            .checked_add(attributes.resize_timeout)
            .ok_or_else(|| Error::InvalidWindowAttributes("resize timeout overflow".into()))?;
        let raw = u64::try_from(state.windows.len())
            .ok()
            .and_then(|n| n.checked_add(1))
            .ok_or_else(|| Error::OperationFailed("window identities exhausted".into()))?;
        let id = WindowId::new(raw);
        state.windows.push(Window {
            id,
            size: PhysicalSize {
                width: width.round() as u32,
                height: height.round() as u32,
            },
            scale: 1.0,
            timeout: attributes.resize_timeout,
            events: VecDeque::new(),
            event_notifier: None,
            lifecycle: Lifecycle::AwaitingInitialResize,
            resizes: Vec::new(),
            frame: None,
            continuous_vsync: None,
            frame_policy: FramePolicy::OnDemand,
            wake: false,
            counters: Counters::default(),
            event_waiters: 0,
            resize_waiters: 0,
            text_input: None,
            edit_menu_state: EditMenuState::default(),
            pointer_cursor: PointerCursor::default(),
            native_views: Vec::new(),
            underlay_rect: None,
            pointer_cursor_commands: 0,
            clipboard_requests: Vec::new(),
            file_panel_requests: Vec::new(),
            desktop: desktop::WindowDesktop::default(),
        });
        Ok(CreatedWindow {
            main: Box::new(Main {
                shared: self.shared.clone(),
                id,
                affinity: PhantomData,
            }),
            endpoint: Box::new(Endpoint {
                shared: self.shared.clone(),
                id,
                initial_preferences: state.initial_preferences,
            }),
        })
    }
    fn request_exit(&mut self) -> std::result::Result<(), Error> {
        self.dispatch.close();
        let mut state = self.shared.lock()?;
        state.exiting = true;
        for w in &mut state.windows {
            destroy(w);
        }
        self.shared.changed.notify_all();
        Ok(())
    }
}
#[cfg(test)]
mod tests;
