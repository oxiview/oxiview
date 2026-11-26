//! Unstable retained UI, reactive mounting, and window-thread orchestration.
//! Trees use logical coordinates; Scenes use physical pixels. Rendering and clocks
//! remain selected by the application composition root.

use oxiview_platform::{
    PhysicalSize, PlatformCommand, ResizeToken, SystemPreferences, WindowEndpoint, WindowEvent,
    WindowWaker,
};
use oxiview_scene::{NodeId as SceneNodeId, Scene};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    time::Duration,
};

mod ui;
mod ui_projection;
mod window_options;
mod window_runtime;
pub use oxiview_text::{
    Affinity, Caret, EditCommand, EditError, EditMode, Editor, NativeEdit, RichText, Selection,
    TextAlign, TextSpan, TextSpanStyle, TextStyle, TextSystem,
};
pub use ui::{
    Action, ActionEvent, ActionSource, Editable, EditorInputError, EditorWindowState, FocusEvent,
    FocusEventKind, FocusPolicy, KEY_SEQUENCE_TIMEOUT, KeyBinding, KeyChord, Keymap, KeymapError,
    NodeId, NodeMeasure, NodeSemantics, PointerEventKind, PreferenceSignals, ReducedMotionPolicy,
    ShortcutKey, UiBatchReport, UiCommandOutcome, UiCommandSender, UiCommands, UiDiagnostics,
    UiDispatchResult, UiError, UiPointerEvent, UiTree, View, component, editable_text, for_each,
    keyed_for, node, rich_text, show, text,
};
pub use window_options::WindowRunOptions;

/// Builds a paragraph style for an official Linear Precision type role.
pub fn linear_text_style(
    role: oxiview_style::linear::TypeRole,
    color: oxiview_base::Color,
) -> TextStyle {
    let metrics = role.metrics();
    TextStyle {
        font_size: metrics.size,
        color,
        family: Some(metrics.font_stack.to_owned()),
        weight: metrics.weight,
        line_height: metrics.line_height / metrics.size,
        align: TextAlign::Start,
    }
}

/// Failures terminate this window loop; affected state is never resumed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A window-owned reactive task or executor operation failed.
    #[error("window reactive runtime failed: {0}")]
    Reactive(#[from] oxiview_reactive::ReactiveError),
    /// Retained UI tree, layout, or event handling failed.
    #[error("UI operation failed: {0}")]
    Ui(#[from] UiError),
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
/// Timing supplied by the backend, never sampled from a clock.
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
    fn needs_frame(self) -> bool {
        self.needs_paint || self.style_animation || self.scroll_animation
    }
}
/// Pure on-demand state machine. No I/O or clock reads.
#[derive(Debug, Default)]
pub struct Scheduler {
    dirty: bool,
    armed: bool,
    suspended: bool,
    scroll_animation: bool,
    style_animation: bool,
    timed: Option<Duration>,
    input: Option<Duration>,
}
impl Scheduler {
    /// Marks application state dirty.
    pub fn invalidate(&mut self) {
        self.dirty = true;
    }
    /// Requests opportunities while retained scroll momentum is active.
    /// Dispatch each opportunity to the UI tree, invalidate if it reports
    /// changed drawing, then publish its current animation state again.
    pub fn set_scroll_animation_active(&mut self, active: bool) {
        self.scroll_animation = active;
    }
    /// Publishes work for an explicitly managed tree. An idle update preserves any dirty frame.
    /// Window loops track demand automatically for trees painted by [`Application::paint`].
    pub fn set_ui_frame_demand(&mut self, demand: FrameDemand) {
        self.dirty |= demand.needs_paint;
        self.style_animation = demand.style_animation;
        self.scroll_animation = demand.scroll_animation;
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
        if self.dirty {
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
        self.dirty = true;
        !self.suspended
    }
    /// Consumes a display opportunity; stale opportunities do not paint twice.
    pub fn frame(&mut self) -> bool {
        self.armed = false;
        self.dirty && !self.suspended
    }
    /// Commits a produced frame and returns its input record, if any.
    /// A resize does not disarm a previously requested backend opportunity.
    pub fn produced(
        &mut self,
        timing: FrameTiming,
        submission_timestamp: Duration,
    ) -> Option<LatencyRecord> {
        self.dirty = false;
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
    fn schedule_if_available(&mut self, can_arm: bool, ui_needs_frame: bool) -> Schedule {
        let request_frame = can_arm
            && (self.dirty || self.scroll_animation || self.style_animation || ui_needs_frame)
            && !self.armed
            && !self.suspended;
        self.armed |= request_frame;
        Schedule {
            request_frame,
            deadline: if self.suspended { None } else { self.timed },
        }
    }
}
/// Scene and its selected root, in physical pixel coordinates.
pub struct PaintedScene {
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
    /// Paints a complete scene at the supplied backend timing, size, and scale.
    /// Trees painted here use this frame's timing and register their demand with this window.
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
    /// Reconfigures or suspends for zero size before painting a resize.
    fn configure(
        &mut self,
        size: PhysicalSize,
        scale_factor: f64,
        display_sync: bool,
    ) -> Result<(), Error>;
    /// Presents the complete selected scene and maps failures into core errors.
    fn present(&mut self, scene: &PaintedScene) -> Result<PresentationOutcome, Error>;
}

/// Runs a window thread to destruction, releasing the presenter before the endpoint.
/// The factory constructs thread-local application/presenter state inside the panic
/// boundary, with endpoint access for native surface initialization. Unexpected
/// unwinds terminate the loop; no captured state is reused.
/// As with all unwind boundaries, aborts and double panics cannot be recovered.
pub fn run_window<A: Application, P: Presenter>(
    endpoint: Box<dyn WindowEndpoint>,
    initialize: impl FnOnce(&mut dyn WindowEndpoint) -> Result<(A, P), Error>,
) -> Result<(), Error> {
    run_window_with_options(endpoint, WindowRunOptions::default(), initialize)
}

/// Runs a window thread with the supplied options for new UI trees.
/// See [`run_window`] for the factory and lifetime contract.
pub fn run_window_with_options<A: Application, P: Presenter>(
    endpoint: Box<dyn WindowEndpoint>,
    options: WindowRunOptions,
    initialize: impl FnOnce(&mut dyn WindowEndpoint) -> Result<(A, P), Error>,
) -> Result<(), Error> {
    WindowTask::new_with_options(endpoint, options, |endpoint| {
        let (application, presenter) = initialize(endpoint)?;
        Ok((Box::new(application), Box::new(presenter)))
    })?
    .run()
}

/// A window's application and presentation state, owned by its assigned thread.
/// A shared thread interleaves turns of several tasks and waits on their endpoints.
pub struct WindowTask<'a> {
    state: WindowLoop,
    options: WindowRunOptions,
    // Cancel scoped tasks before releasing application and presentation state.
    runtime: window_runtime::WindowRuntime,
    application: Box<dyn Application + 'a>,
    presenter: Box<dyn Presenter + 'a>,
    waker: WindowWaker,
    // The endpoint must outlive the presenter, including on error or unwind.
    endpoint: Box<dyn WindowEndpoint>,
}

/// The outcome of one nonblocking window turn.
pub enum WindowTurn<'a> {
    /// The terminal event was processed and the window released.
    Finished,
    /// A turn made progress. Check again after other windows have had a turn.
    Progress(WindowTask<'a>),
    /// No event or deadline was ready.
    Idle {
        /// The local state to keep until the next turn.
        window: WindowTask<'a>,
        /// The maximum wall-clock sleep. None relies on endpoint notifications.
        timeout: Option<Duration>,
    },
}

type WindowParts<'a> = (Box<dyn Application + 'a>, Box<dyn Presenter + 'a>);

enum TurnStatus {
    Finished,
    Progress,
    Idle(Option<Duration>),
}

impl<'a> WindowTask<'a> {
    /// Initializes application and presenter state inside the window's reactive scope.
    /// Register a shared-thread endpoint notifier before calling this method.
    pub fn new(
        endpoint: Box<dyn WindowEndpoint>,
        initialize: impl FnOnce(&mut dyn WindowEndpoint) -> Result<WindowParts<'a>, Error>,
    ) -> Result<Self, Error> {
        Self::new_with_options(endpoint, WindowRunOptions::default(), initialize)
    }

    /// Initializes a window with the supplied options for new UI trees.
    /// See [`Self::new`] for the factory and endpoint contract.
    pub fn new_with_options(
        mut endpoint: Box<dyn WindowEndpoint>,
        options: WindowRunOptions,
        initialize: impl FnOnce(&mut dyn WindowEndpoint) -> Result<WindowParts<'a>, Error>,
    ) -> Result<Self, Error> {
        window_boundary(move || {
            let waker = endpoint.waker();
            let runtime = window_runtime::WindowRuntime::new(waker.clone())?;
            let (application, presenter, state) = options.scope(|| {
                runtime.enter(|| {
                    let (mut application, presenter) = initialize(&mut *endpoint)?;
                    match WindowLoop::new(&mut *endpoint, &mut *application, &runtime) {
                        Ok(state) => Ok((application, presenter, state)),
                        Err(error) => runtime.finish(Err(error)),
                    }
                })
            })?;
            Ok(Self {
                state,
                options,
                runtime,
                application,
                presenter,
                waker,
                endpoint,
            })
        })
    }

    /// Blocks on this window's endpoint until destruction.
    pub fn run(self) -> Result<(), Error> {
        window_boundary(move || {
            let mut window = self;
            window.runtime.enter(|| {
                let result = window.state.run_blocking(
                    &mut *window.endpoint,
                    &mut *window.application,
                    &mut *window.presenter,
                    &window.runtime,
                    &window.waker,
                    window.options,
                );
                window.options.scope(|| window.runtime.finish(result))
            })
        })
    }

    /// Polls one turn without waiting. The task is dropped on failure.
    pub fn poll(mut self) -> Result<WindowTurn<'a>, Error> {
        window_boundary(move || {
            let result = self.runtime.enter(|| {
                let deadline = self.state.schedule(&mut *self.endpoint, &self.runtime)?;
                let event = self.endpoint.poll_event()?;
                let delivered = event.is_some();
                if let Some(event) = event
                    && !self.options.scope(|| {
                        self.state.event(
                            &mut *self.endpoint,
                            &mut *self.application,
                            &mut *self.presenter,
                            &self.runtime,
                            &self.waker,
                            event,
                        )
                    })?
                {
                    return Ok(TurnStatus::Finished);
                }
                // Deliver the event first, then advance a due timer even under
                // a continuous stream of events for this window.
                if let Some(deadline) = deadline.filter(|deadline| self.endpoint.now() >= *deadline)
                {
                    self.state.scheduler.deadline_reached(deadline);
                    return Ok(TurnStatus::Progress);
                }
                if delivered {
                    return Ok(TurnStatus::Progress);
                }
                Ok(TurnStatus::Idle(deadline.and_then(|deadline| {
                    self.endpoint.deadline_timeout(deadline)
                })))
            });
            match result {
                Ok(TurnStatus::Progress) => Ok(WindowTurn::Progress(self)),
                Ok(TurnStatus::Idle(timeout)) => Ok(WindowTurn::Idle {
                    window: self,
                    timeout,
                }),
                result => {
                    self.options.scope(|| {
                        self.runtime
                            .enter(|| self.runtime.finish(result.map(|_| ())))
                    })?;
                    Ok(WindowTurn::Finished)
                }
            }
        })
    }
}

fn window_boundary<T>(callback: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    // Owned window state is dropped inside the boundary when a turn unwinds.
    match catch_unwind(AssertUnwindSafe(callback)) {
        Ok(result) => {
            if let Err(error) = &result {
                tracing::error!(%error, "window loop terminated");
            }
            result
        }
        Err(_) => {
            tracing::error!("unexpected panic terminated window loop");
            eprintln!("oxiview: unexpected panic terminated window loop");
            Err(Error::Panicked)
        }
    }
}
#[cfg(test)]
fn window_loop(
    endpoint: &mut dyn WindowEndpoint,
    application: &mut impl Application,
    presenter: &mut impl Presenter,
) -> Result<(), Error> {
    let runtime = window_runtime::WindowRuntime::new(endpoint.waker())?;
    let waker = endpoint.waker();
    runtime.enter(|| {
        let mut state = WindowLoop::new(endpoint, application, &runtime)?;
        runtime.finish(state.run_blocking(
            endpoint,
            application,
            presenter,
            &runtime,
            &waker,
            WindowRunOptions::default(),
        ))
    })
}

struct WindowLoop {
    scheduler: Scheduler,
    size: PhysicalSize,
    scale: f64,
    pending_resize: Option<ResizeToken>,
    waiting_frame: Option<FrameTiming>,
    closing: bool,
}

impl WindowLoop {
    fn new(
        endpoint: &mut dyn WindowEndpoint,
        application: &mut dyn Application,
        runtime: &window_runtime::WindowRuntime,
    ) -> Result<Self, Error> {
        let mut scheduler = Scheduler::default();
        let size = PhysicalSize {
            width: 0,
            height: 0,
        };
        scheduler.resize(size);
        if endpoint.capabilities().desktop.pointer_cursor {
            runtime.enable_pointer_cursor();
        }
        application.initialize_preferences(endpoint.preferences())?;
        runtime.poll_ready()?;
        let closing = flush_platform(endpoint, application, runtime, false)?;
        Ok(Self {
            scheduler,
            size,
            scale: 1.0,
            pending_resize: None,
            waiting_frame: None,
            closing,
        })
    }

    fn schedule(
        &mut self,
        endpoint: &mut dyn WindowEndpoint,
        runtime: &window_runtime::WindowRuntime,
    ) -> Result<Option<Duration>, Error> {
        let output = self.scheduler.schedule_if_available(
            self.waiting_frame.is_none() && !self.closing,
            runtime.frame_demand().needs_frame(),
        );
        if output.request_frame {
            match endpoint.request_frame() {
                Err(oxiview_platform::Error::WindowDestroyed) => {
                    self.closing = true;
                    self.scheduler.cancel_timed_request();
                    return Ok(None);
                }
                result => result?,
            }
        }
        Ok(output.deadline)
    }

    fn run_blocking(
        &mut self,
        endpoint: &mut dyn WindowEndpoint,
        application: &mut dyn Application,
        presenter: &mut dyn Presenter,
        runtime: &window_runtime::WindowRuntime,
        waker: &WindowWaker,
        options: WindowRunOptions,
    ) -> Result<(), Error> {
        loop {
            let event = if let Some(deadline) = self.schedule(endpoint, runtime)? {
                match endpoint.wait_event_until(deadline)? {
                    Some(event) => event,
                    None => {
                        self.scheduler.deadline_reached(deadline);
                        continue;
                    }
                }
            } else {
                endpoint.wait_event()?
            };
            if !options
                .scope(|| self.event(endpoint, application, presenter, runtime, waker, event))?
            {
                return Ok(());
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn event(
        &mut self,
        endpoint: &mut dyn WindowEndpoint,
        application: &mut dyn Application,
        presenter: &mut dyn Presenter,
        runtime: &window_runtime::WindowRuntime,
        waker: &WindowWaker,
        event: WindowEvent,
    ) -> Result<bool, Error> {
        if matches!(event, WindowEvent::Destroyed) {
            application.event(&event, &mut self.scheduler, waker)?;
            return Ok(false);
        }
        if self.closing {
            return Ok(true);
        }
        runtime.observe_pointer(&event);
        if matches!(event, WindowEvent::Wake) {
            // Poll before application Wake handling so property bindings are ready
            // for that callback's normal UI flush and scheduler invalidation.
            runtime.poll_ready()?;
        }
        match &event {
            WindowEvent::RedrawRequested => self.scheduler.redraw(),
            WindowEvent::ScaleFactorChanged { scale_factor } => self.scale = *scale_factor,
            _ => {}
        }
        if event != WindowEvent::PresentationReady {
            application.event(&event, &mut self.scheduler, waker)?;
        }
        let demand = runtime.frame_demand();
        if demand.needs_paint
            || (matches!(event, WindowEvent::Frame { .. }) && demand.needs_frame())
        {
            // Keep drawing work pending until presentation succeeds, even if
            // painting settles the motion or the presenter skips this attempt.
            self.scheduler.invalidate();
        }
        if let WindowEvent::PointerMoved { timestamp, .. }
        | WindowEvent::PointerButton { timestamp, .. }
        | WindowEvent::PointerLeft { timestamp }
        | WindowEvent::Wheel { timestamp, .. }
        | WindowEvent::Scroll { timestamp, .. }
        | WindowEvent::ActivationChanged { timestamp, .. }
        | WindowEvent::VisibilityChanged { timestamp, .. }
        | WindowEvent::PointerInterrupted { timestamp }
        | WindowEvent::Key { timestamp, .. } = &event
        {
            self.scheduler.input(*timestamp);
        }
        if let WindowEvent::TextInput(input) = &event {
            self.scheduler.input(input.timestamp);
        }
        let close_requested =
            matches!(event, WindowEvent::CloseRequested) && application.should_close();
        if flush_platform(endpoint, application, runtime, close_requested)? {
            self.closing = true;
            self.waiting_frame = None;
            self.scheduler.cancel_timed_request();
            return Ok(true);
        }
        let resumed = matches!(event, WindowEvent::PresentationReady | WindowEvent::Wake);
        let mut check_drawable = resumed;
        let mut painted = false;
        match event {
            WindowEvent::Resized {
                display_sync,
                physical_size,
                scale_factor,
                token,
                predicted_presentation_timestamp,
                refresh_interval,
            } => {
                let _span = tracing::info_span!("resize", ?physical_size, ?token).entered();
                // Configure retires the old acquisition before changing the surface.
                // Its late notification can safely arrive after this transaction.
                self.waiting_frame = None;
                self.size = physical_size;
                self.scale = scale_factor;
                presenter.configure(self.size, self.scale, display_sync)?;
                self.pending_resize = Some(token);
                let presented = if self.scheduler.resize(self.size) {
                    painted = true;
                    produce(
                        || endpoint.now(),
                        application,
                        presenter,
                        &mut self.scheduler,
                        FrameTiming {
                            predicted_presentation_timestamp,
                            refresh_interval,
                            kind: FrameKind::Resize,
                        },
                        self.size,
                        self.scale,
                    )? == PresentationOutcome::Presented
                } else {
                    true // Zero size suspends without requiring a drawable.
                };
                if presented {
                    acknowledge_pending(endpoint, &mut self.pending_resize)?;
                }
            }
            WindowEvent::Frame {
                predicted_presentation_timestamp,
                refresh_interval,
            } if self.scheduler.frame() => {
                self.waiting_frame = Some(FrameTiming {
                    predicted_presentation_timestamp,
                    refresh_interval,
                    kind: FrameKind::Vsync,
                });
                check_drawable = true;
            }
            _ => {}
        }
        if check_drawable
            && let Some(timing) = self.waiting_frame
            && let std::task::Poll::Ready(accepted) = presenter.prepare_frame_for(waker, timing)?
        {
            self.waiting_frame = None;
            if !accepted {
                return Ok(true);
            }
            if resumed
                && !timing.refresh_interval.is_zero()
                && endpoint
                    .now()
                    .saturating_sub(timing.predicted_presentation_timestamp)
                    >= timing.refresh_interval
            {
                // A drawable delayed past an entire display interval can serve
                // the next slot. Keep the invalidation and original input time.
                return Ok(true);
            }
            let outcome = produce(
                || endpoint.now(),
                application,
                presenter,
                &mut self.scheduler,
                timing,
                self.size,
                self.scale,
            )?;
            painted = true;
            if outcome == PresentationOutcome::Presented {
                acknowledge_pending(endpoint, &mut self.pending_resize)?;
            }
        }
        if painted && flush_platform(endpoint, application, runtime, false)? {
            self.closing = true;
            self.scheduler.cancel_timed_request();
        }
        Ok(true)
    }
}

fn flush_platform(
    endpoint: &mut dyn WindowEndpoint,
    application: &mut dyn Application,
    runtime: &window_runtime::WindowRuntime,
    mut close: bool,
) -> Result<bool, Error> {
    let mut commands = Vec::new();
    application.flush_platform(&mut commands)?;
    if let Some(index) = commands
        .iter()
        .position(|command| matches!(command, PlatformCommand::Close))
    {
        commands.truncate(index);
        close = true;
    }
    commands.extend(runtime.cursor_command(close));
    match endpoint.flush_platform(commands) {
        Err(oxiview_platform::Error::WindowDestroyed) => return Ok(true),
        result => result?,
    }
    if close {
        endpoint.request_close()?;
    }
    Ok(close)
}
fn acknowledge_pending(
    endpoint: &mut dyn WindowEndpoint,
    pending: &mut Option<ResizeToken>,
) -> Result<(), Error> {
    if let Some(token) = pending.take() {
        match endpoint.acknowledge_resize(token) {
            Err(oxiview_platform::Error::InvalidResizeToken) => {
                tracing::warn!(?token, "resize token expired before acknowledgement");
            }
            result => result?,
        }
    }
    Ok(())
}
fn produce(
    now: impl FnOnce() -> Duration,
    application: &mut dyn Application,
    presenter: &mut dyn Presenter,
    scheduler: &mut Scheduler,
    timing: FrameTiming,
    size: PhysicalSize,
    scale: f64,
) -> Result<PresentationOutcome, Error> {
    let _frame = tracing::info_span!("frame", ?timing).entered();
    let scene =
        window_runtime::with_frame_timing(timing, || application.paint(timing, size, scale))?;
    let outcome = {
        let _present = tracing::info_span!("present").entered();
        presenter.present(&scene)?
    };
    if outcome == PresentationOutcome::Presented {
        let submission_timestamp = now();
        let latency = scheduler.produced(timing, submission_timestamp);
        application.frame_submitted(FrameSubmission {
            timing,
            submission_timestamp,
            latency,
        });
    }
    Ok(outcome)
}

#[cfg(test)]
mod frame_submission_tests;
#[cfg(test)]
mod tests;
