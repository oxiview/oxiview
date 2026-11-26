//! Unstable headless adapter for the platform context.
//!
//! No rendering or scheduling of application work occurs here. A shared
//! foundation ManualClock starts at zero and advances only through Driver.
//! The mutex makes clock changes and event/deadline decisions atomic across
//! threads; ManualScheduler is unnecessary because there are no application
//! tasks, and no randomness is consumed.
//!
//! Vsync boundaries are positive multiples of the configured refresh interval.
//! An armed request produces one event at the first boundary strictly after the
//! request, with predicted presentation equal to that boundary (zero latency).
//! Resize predictions, including the initial resize, use the first boundary
//! strictly after resize virtual time and the configured refresh interval.
//! Advancing over several boundaries never produces unsolicited frames.
//!
//! The creating thread is the simulated main thread. Safe portable std cannot
//! identify the process main thread; native backends must enforce that stronger
//! requirement. All fallible operations reject poisoned state. The infallible
//! port clock accessor reads the last stored clock even after poison.
//! Driver calls are serialized; concurrent producer order follows mutex order.

mod desktop;

use oxiview_base::{Clock, ManualClock, NativeSurfaceHandle, Point};
use oxiview_platform::*;
use std::{
    collections::VecDeque,
    marker::PhantomData,
    path::PathBuf,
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
struct Window {
    id: WindowId,
    size: PhysicalSize,
    scale: f64,
    timeout: Duration,
    events: VecDeque<WindowEvent>,
    event_notifier: Option<Arc<dyn Fn() + Send + Sync>>,
    initial: bool,
    resizes: Vec<Resize>,
    alive: bool,
    endpoint: bool,
    frame: Option<Duration>,
    wake: bool,
    counters: Counters,
    event_waiters: usize,
    resize_waiters: usize,
    text_input: Option<TextInputSnapshot>,
    pointer_cursor: PointerCursor,
    pointer_cursor_commands: u64,
    clipboard_requests: Vec<ClipboardRequest>,
    file_panel_requests: Vec<FilePanelRequest>,
    desktop: desktop::WindowDesktop,
}
impl Window {
    fn enqueue(&mut self, event: WindowEvent) {
        self.events.push_back(event);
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
    if w.alive {
        Ok(())
    } else {
        Err(Error::WindowDestroyed.into())
    }
}
fn capabilities() -> Capabilities {
    use SystemPreference::*;
    Capabilities {
        frame_policies: vec![FramePolicy::OnDemand],
        native_surface: false,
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
    if w.alive {
        w.alive = false;
        w.frame = None;
        w.wake = false;
        w.events.clear();
        w.text_input = None;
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
                if state.windows.iter().all(|w| !w.alive && !w.endpoint) {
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
        if w.alive && w.initial {
            resize(w, now, state.interval)?;
            w.initial = false;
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
            initial: true,
            resizes: Vec::new(),
            alive: true,
            endpoint: true,
            frame: None,
            wake: false,
            counters: Counters::default(),
            event_waiters: 0,
            resize_waiters: 0,
            text_input: None,
            pointer_cursor: PointerCursor::default(),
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
struct Main {
    shared: Arc<Shared>,
    id: WindowId,
    affinity: PhantomData<Rc<()>>,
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
struct Endpoint {
    shared: Arc<Shared>,
    id: WindowId,
    initial_preferences: SystemPreferences,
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
            let w = window(&mut state, self.id)?;
            if let Some(event) = w.events.pop_front() {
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
                w.endpoint = false;
                notifier = w.event_notifier.take();
            }
            self.shared.changed.notify_all();
        }
        drop(notifier);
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
        live(window(&mut state, self.id)?)?;
        if policy != FramePolicy::OnDemand {
            return Err(Error::UnsupportedFramePolicy(policy));
        }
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
                PlatformCommand::Clipboard(request) => w.clipboard_requests.push(request),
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

impl Driver {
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
        if target < state.clock.now() {
            return Err(DriverError::Invalid("clock cannot move backwards"));
        }
        state.clock.set(target);
        for w in &mut state.windows {
            if let Some(boundary) = w.frame.filter(|b| *b <= target) {
                w.enqueue(WindowEvent::Frame {
                    predicted_presentation_timestamp: boundary,
                    refresh_interval: state.interval,
                });
                w.frame = None;
                w.counters.frames += 1;
            } else if w.alive {
                w.notify_events();
            }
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
    fn inject(&self, id: WindowId, make: impl FnOnce(Duration) -> WindowEvent) -> Result<()> {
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
    /// Injects one phase of a continuous scroll stream, in logical units.
    /// Use the same virtual clock origin for phase and frame timestamps.
    pub fn scroll(
        &self,
        id: WindowId,
        position: Point,
        delta_x: f64,
        delta_y: f64,
        phase: ScrollPhase,
        timestamp: Option<Duration>,
    ) -> Result<()> {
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
    /// Injects a key transition using unshifted US logical identities and no modifiers.
    pub fn key(
        &self,
        id: WindowId,
        code: KeyCode,
        pressed: bool,
        repeat: bool,
        timestamp: Option<Duration>,
    ) -> Result<()> {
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
        if w.initial {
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
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests;
