//! Managed window host. One [`ManagedWindow`] owns a retained tree, logical
//! viewport, monotonic backend clock, text-input publication, and frame demand.

use oxiview_base::Size;
use oxiview_core::{
    EditorInputError, UiCommands, UiDispatchResult, UiError, UiPointerEvent, UiTree, View,
};
use oxiview_platform::{
    PhysicalSize, PlatformCommand, SystemPreferences, TextInputSnapshot, WindowEvent, WindowWaker,
};
use oxiview_window::{Application, FrameSubmission, FrameTiming, PaintedScene, Scheduler};
use std::time::Duration;

/// Maps a retained UI failure into the window error used by application runners.
pub fn ui_error(error: UiError) -> oxiview_window::Error {
    oxiview_window::Error::Ui(Box::new(error))
}

/// Per-event context supplied to [`WindowHost::event`] after retained UI dispatch.
pub struct HostTurn<'a> {
    /// Current logical window viewport (`physical_size / scale_factor`).
    pub viewport: Size,
    /// Monotonic backend timestamp observed up to this turn.
    pub now: Duration,
    /// Outcome of `UiTree::dispatch` for this event.
    pub dispatch: &'a UiDispatchResult,
    /// Window frame scheduler for custom deadlines or invalidation.
    pub scheduler: &'a mut Scheduler,
    /// Cross-thread waker for this window.
    pub waker: &'a WindowWaker,
}

/// Application callbacks for a [`ManagedWindow`].
///
/// Every method has a default, so a stateless or signal-driven host implements none.
pub trait WindowHost {
    /// The tree has already stored `preferences`.
    fn preferences_changed(
        &mut self,
        _tree: &mut UiTree,
        _viewport: Size,
        _preferences: SystemPreferences,
    ) -> Result<(), oxiview_window::Error> {
        Ok(())
    }
    /// Observes one pointer delivery while retained handlers are running.
    fn pointer_event(
        &mut self,
        _event: &UiPointerEvent,
        _tree: &UiTree,
        _commands: &mut UiCommands,
    ) {
    }
    /// Runs after retained dispatch, with the logical viewport and monotonic clock.
    fn event(
        &mut self,
        _event: &WindowEvent,
        _tree: &mut UiTree,
        _turn: &mut HostTurn<'_>,
    ) -> Result<(), oxiview_window::Error> {
        Ok(())
    }
    /// Earliest host deadline. Coalesced with caret blinks through [`Scheduler::request_at`].
    fn next_deadline(&self) -> Option<Duration> {
        None
    }
    /// Runs immediately before retained painting.
    ///
    /// `resized` is true when the logical viewport differs from the previous paint.
    fn before_paint(
        &mut self,
        _tree: &mut UiTree,
        _viewport: Size,
        _resized: bool,
        _timing: FrameTiming,
    ) -> Result<(), oxiview_window::Error> {
        Ok(())
    }
    /// Appends platform commands after retained UI, before text-input publication.
    fn flush_platform(
        &mut self,
        _tree: &mut UiTree,
        _viewport: Size,
        _commands: &mut Vec<PlatformCommand>,
    ) -> Result<(), oxiview_window::Error> {
        Ok(())
    }
    /// Whether user close intent should close the window. Defaults to yes.
    fn should_close(&mut self, _tree: &mut UiTree) -> bool {
        true
    }
    /// A frame was submitted. This does not confirm display scanout.
    fn frame_submitted(&mut self, _tree: &UiTree, _frame: FrameSubmission) {}
    /// The window received [`WindowEvent::Destroyed`].
    fn destroyed(&mut self, _tree: &mut UiTree) {}
}

impl WindowHost for () {}

/// Retained window state plus an optional [`WindowHost`].
///
/// The default host is [`()`], a ready-made declarative view.
pub struct ManagedWindow<H = ()> {
    tree: UiTree,
    host: H,
    viewport: Size,
    /// Logical viewport last supplied to [`WindowHost::before_paint`].
    /// Event handling publishes the new viewport before paint, so the resized
    /// flag compares against this baseline rather than the value at paint entry.
    reported_viewport: Size,
    physical_size: PhysicalSize,
    scale_factor: f64,
    now: Duration,
    published_input: Option<TextInputSnapshot>,
    caret_deadline: Option<Duration>,
}

impl<H> ManagedWindow<H> {
    /// Owns `tree` and `host` at a sanitized logical viewport and scale `1.0`.
    pub fn new(tree: UiTree, initial_viewport: Size, host: H) -> Self {
        let viewport = Size::new(
            finite_extent(initial_viewport.width()),
            finite_extent(initial_viewport.height()),
        );
        Self {
            tree,
            host,
            viewport,
            reported_viewport: viewport,
            physical_size: PhysicalSize {
                width: physical_pixels(viewport.width()),
                height: physical_pixels(viewport.height()),
            },
            scale_factor: 1.0,
            now: Duration::ZERO,
            published_input: None,
            caret_deadline: None,
        }
    }
    /// Returns the retained tree.
    pub fn tree(&self) -> &UiTree {
        &self.tree
    }
    /// Returns the retained tree for mutation on the window thread.
    pub fn tree_mut(&mut self) -> &mut UiTree {
        &mut self.tree
    }
    /// Returns the host.
    pub fn host(&self) -> &H {
        &self.host
    }
    /// Returns the host for mutation on the window thread.
    pub fn host_mut(&mut self) -> &mut H {
        &mut self.host
    }
    /// Returns the logical viewport.
    pub fn viewport(&self) -> Size {
        self.viewport
    }
    /// Returns the physical pixels per logical unit last observed.
    pub fn scale_factor(&self) -> f64 {
        self.scale_factor
    }
    /// Returns the physical window size last observed.
    pub fn physical_size(&self) -> PhysicalSize {
        self.physical_size
    }
    /// Returns the monotonic backend time last observed.
    pub fn now(&self) -> Duration {
        self.now
    }
    fn publish_surface(&mut self, physical_size: PhysicalSize, scale_factor: f64) {
        self.physical_size = physical_size;
        self.scale_factor = scale_factor;
        if scale_factor > 0.0 && scale_factor.is_finite() {
            self.viewport = Size::new(
                f64::from(physical_size.width) / scale_factor,
                f64::from(physical_size.height) / scale_factor,
            );
        }
    }
    fn advance_now(&mut self, timestamp: Duration) {
        self.now = self.now.max(timestamp);
    }
    fn observe(&mut self, event: &WindowEvent) {
        match event {
            WindowEvent::Resized {
                physical_size,
                scale_factor,
                predicted_presentation_timestamp,
                ..
            } => {
                self.publish_surface(*physical_size, *scale_factor);
                self.advance_now(*predicted_presentation_timestamp);
            }
            WindowEvent::Frame {
                predicted_presentation_timestamp,
                ..
            } => self.advance_now(*predicted_presentation_timestamp),
            WindowEvent::ScaleFactorChanged { scale_factor } => {
                self.publish_surface(self.physical_size, *scale_factor);
            }
            WindowEvent::PointerMoved { timestamp, .. }
            | WindowEvent::PointerButton { timestamp, .. }
            | WindowEvent::PointerLeft { timestamp }
            | WindowEvent::PointerInterrupted { timestamp }
            | WindowEvent::Wheel { timestamp, .. }
            | WindowEvent::Scroll { timestamp, .. }
            | WindowEvent::ActivationChanged { timestamp, .. }
            | WindowEvent::VisibilityChanged { timestamp, .. }
            | WindowEvent::Key { timestamp, .. } => self.advance_now(*timestamp),
            WindowEvent::TextInput(input) => self.advance_now(input.timestamp),
            _ => {}
        }
    }
}

impl ManagedWindow {
    /// Creates a declarative window and mounts `build`'s view on the persistent root.
    pub fn from_view(
        initial_viewport: Size,
        build: impl FnOnce(&mut UiTree) -> Result<View, oxiview_window::Error>,
    ) -> Result<Self, oxiview_window::Error> {
        mount_view(initial_viewport, build)
    }
}

impl<H: WindowHost> Application for ManagedWindow<H> {
    fn initialize_preferences(
        &mut self,
        preferences: SystemPreferences,
    ) -> Result<(), oxiview_window::Error> {
        self.tree
            .set_system_preferences(preferences)
            .map_err(ui_error)?;
        self.host
            .preferences_changed(&mut self.tree, self.viewport, preferences)
    }
    fn event(
        &mut self,
        event: &WindowEvent,
        scheduler: &mut Scheduler,
        waker: &WindowWaker,
    ) -> Result<(), oxiview_window::Error> {
        self.observe(event);
        if let WindowEvent::TextInput(input) = event {
            match self
                .tree
                .apply_text_input_event(input.clone(), self.viewport)
            {
                Ok(_) | Err(EditorInputError::Edit(_)) => {}
                Err(EditorInputError::Ui(error)) => return Err(ui_error(error)),
            }
        }
        let dispatch = {
            let host = &mut self.host;
            self.tree
                .dispatch(event, self.viewport, |pointer, tree, commands| {
                    host.pointer_event(pointer, tree, commands);
                })
                .map_err(ui_error)?
        };
        if matches!(event, WindowEvent::Destroyed) {
            self.host.destroyed(&mut self.tree);
            scheduler.cancel_timed_request();
            self.caret_deadline = None;
            return Ok(());
        }
        if let WindowEvent::PreferencesChanged { preferences } = event {
            self.host
                .preferences_changed(&mut self.tree, self.viewport, *preferences)?;
        }
        // Drop the previous caret deadline before the host arms its own.
        if self.caret_deadline.take().is_some() {
            scheduler.cancel_timed_request();
        }
        {
            let mut turn = HostTurn {
                viewport: self.viewport,
                now: self.now,
                dispatch: &dispatch,
                scheduler,
                waker,
            };
            self.host.event(event, &mut self.tree, &mut turn)?;
        }
        let (_, caret_at) = self.tree.advance_editor_caret(self.now).map_err(ui_error)?;
        self.caret_deadline = caret_at;
        if let Some(at) = caret_at {
            scheduler.request_at(at);
        }
        if let Some(at) = self.host.next_deadline() {
            scheduler.request_at(at);
        }
        scheduler.set_ui_frame_demand(self.tree.frame_demand());
        Ok(())
    }
    fn paint(
        &mut self,
        timing: FrameTiming,
        size: PhysicalSize,
        scale: f64,
    ) -> Result<PaintedScene, oxiview_window::Error> {
        self.publish_surface(size, scale);
        let resized = self.viewport != self.reported_viewport;
        self.host
            .before_paint(&mut self.tree, self.viewport, resized, timing)?;
        let scene = self.tree.paint(self.viewport, scale).map_err(ui_error)?;
        self.reported_viewport = self.viewport;
        Ok(scene)
    }
    fn flush_platform(
        &mut self,
        commands: &mut Vec<PlatformCommand>,
    ) -> Result<(), oxiview_window::Error> {
        self.host
            .flush_platform(&mut self.tree, self.viewport, commands)?;
        let input = self
            .tree
            .focused_text_input_snapshot(self.viewport)
            .map_err(ui_error)?;
        if input != self.published_input {
            commands.push(PlatformCommand::TextInput(input.clone()));
            self.published_input = input;
        }
        Ok(())
    }
    fn should_close(&mut self) -> bool {
        self.host.should_close(&mut self.tree)
    }
    fn frame_submitted(&mut self, frame: FrameSubmission) {
        self.host.frame_submitted(&self.tree, frame);
    }
}

pub(crate) fn mount_host<H: WindowHost>(
    logical_size: Size,
    build: impl FnOnce(&mut UiTree) -> Result<H, oxiview_window::Error>,
) -> Result<ManagedWindow<H>, oxiview_window::Error> {
    let mut tree = UiTree::new().map_err(ui_error)?;
    let host = build(&mut tree)?;
    Ok(ManagedWindow::new(tree, logical_size, host))
}

pub(crate) fn mount_view(
    logical_size: Size,
    build: impl FnOnce(&mut UiTree) -> Result<View, oxiview_window::Error>,
) -> Result<ManagedWindow, oxiview_window::Error> {
    mount_host(logical_size, |tree| {
        let view = build(tree)?;
        let root = tree.root();
        tree.mount(root, view).map_err(ui_error)?;
        Ok(())
    })
}

fn finite_extent(value: f64) -> f64 {
    if value.is_finite() && value >= 0.0 {
        value
    } else {
        0.0
    }
}

fn physical_pixels(value: f64) -> u32 {
    let rounded = if value.is_finite() {
        value.round()
    } else {
        0.0
    };
    if rounded > 0.0 && rounded <= f64::from(u32::MAX) {
        rounded as u32
    } else if rounded > f64::from(u32::MAX) {
        u32::MAX
    } else {
        0
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::WindowHost;
    use crate::{
        AppConfig, AppWindow, HeadlessControl, HeadlessOutput, run_headless_multi_window, ui_error,
    };
    use oxiview_base::{Color, Point, Size};
    use oxiview_core::{PointerEventKind, UiTree, node};
    use oxiview_platform::{
        ClipboardRequest, PhysicalSize, PlatformCommand, PointerButton, RequestId,
        SystemAppearance, SystemPreferences, WindowEvent, WindowId,
    };
    use oxiview_platform_headless::{HeadlessPlatform, ResizeOutcome, WaitKind};
    use oxiview_style::{Length, Position, Style};
    use oxiview_window::FrameTiming;
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
            mpsc::{self, Receiver, Sender},
        },
        thread::{self, JoinHandle},
        time::{Duration, Instant},
    };
    const WAIT: Duration = Duration::from_secs(5);
    const INTERVAL: Duration = Duration::from_millis(10);
    const WIDTH: f64 = 8.0;
    const HEIGHT: f64 = 6.0;
    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }
    fn config() -> AppConfig {
        AppConfig {
            title: "managed".into(),
            logical_size: Size::new(WIDTH, HEIGHT),
            resize_timeout: Duration::from_secs(1),
        }
    }
    fn color(rgba: [u8; 4]) -> Color {
        Color::from_rgba8(rgba[0], rgba[1], rgba[2], rgba[3])
    }
    fn cover(background: Color) -> Style {
        let mut style = Style {
            background,
            ..Style::default()
        };
        style.layout.position = Position::Absolute;
        style.layout.inset.left = Length::Points(0.0);
        style.layout.inset.top = Length::Points(0.0);
        style.layout.width = Length::Points(WIDTH);
        style.layout.height = Length::Points(HEIGHT);
        style
    }
    fn pixel(output: &HeadlessOutput, x: u32, y: u32) -> (u32, u32, [u8; 4]) {
        let image = output.snapshot().unwrap().image.expect("rendered image");
        let start = (y as usize * image.width() as usize + x as usize) * 4;
        let sample = image.pixels()[start..start + 4].try_into().unwrap();
        (image.width(), image.height(), sample)
    }
    struct Session {
        driver: HeadlessControl,
        id: WindowId,
        output: HeadlessOutput,
        allow_close: Option<Arc<AtomicBool>>,
        done: Receiver<Result<(), crate::AppError>>,
        worker: Option<JoinHandle<()>>,
    }
    impl Session {
        fn start(
            preferences: SystemPreferences,
            window: crate::AppWindow,
            allow_close: Option<Arc<AtomicBool>>,
        ) -> Self {
            let (ready_tx, ready_rx) = mpsc::channel();
            let (done_tx, done_rx) = mpsc::channel();
            let worker = thread::spawn(move || {
                let (platform, driver) =
                    HeadlessPlatform::new_with_preferences(INTERVAL, preferences).unwrap();
                let result =
                    run_headless_multi_window(platform, vec![window], move |_, outputs| {
                        ready_tx
                            .send((driver.clone(), outputs.to_vec()))
                            .map_err(|error| {
                                oxiview_platform::Error::OperationFailed(error.to_string())
                            })?;
                        Ok(())
                    });
                let _ = done_tx.send(result);
            });
            let (driver, outputs) = ready_rx.recv_timeout(WAIT).unwrap();
            let (id, output) = outputs.into_iter().next().unwrap();
            Self {
                driver,
                id,
                output,
                allow_close,
                done: done_rx,
                worker: Some(worker),
            }
        }
        fn shutdown(&mut self) -> Result<(), crate::AppError> {
            if let Some(allow) = &self.allow_close {
                allow.store(true, Ordering::SeqCst);
            }
            let _ = self.driver.request_user_close(self.id);
            let result = self
                .done
                .recv_timeout(WAIT)
                .unwrap_or_else(|_| Err(crate::Error::Operation("runner did not finish".into())));
            if let Some(worker) = self.worker.take() {
                worker.join().unwrap();
            }
            result
        }
    }
    impl Drop for Session {
        fn drop(&mut self) {
            if self.worker.is_some() {
                let _ = self.shutdown();
            }
        }
    }
    fn until<T>(rx: &Receiver<Note>, mut match_note: impl FnMut(Note) -> Option<T>) -> T {
        let deadline = Instant::now() + WAIT;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(!remaining.is_zero(), "timed out waiting for host note");
            let note = rx.recv_timeout(remaining).expect("host note");
            if let Some(found) = match_note(note) {
                return found;
            }
        }
    }
    #[derive(Clone, Debug)]
    enum Note {
        Preferences {
            viewport: Size,
            appearance: Option<SystemAppearance>,
            observed: Option<SystemAppearance>,
        },
        Turn {
            kind: &'static str,
            viewport: Size,
            now: Duration,
        },
        Paint {
            viewport: Size,
            resized: bool,
        },
        Close(bool),
    }
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Phase {
        Idle,
        Early,
        Late(Duration),
        Done,
    }
    struct Probe {
        tx: Sender<Note>,
        allow_close: Arc<AtomicBool>,
        flushed: bool,
        moves: u8,
        phase: Phase,
    }
    impl WindowHost for Probe {
        fn preferences_changed(
            &mut self,
            tree: &mut UiTree,
            viewport: Size,
            preferences: SystemPreferences,
        ) -> Result<(), oxiview_window::Error> {
            let observed = tree
                .preference_signals()
                .appearance()
                .map_err(|error| oxiview_window::Error::Application(error.to_string()))?;
            let _ = self.tx.send(Note::Preferences {
                viewport,
                appearance: preferences.appearance,
                observed,
            });
            Ok(())
        }
        fn event(
            &mut self,
            event: &WindowEvent,
            _tree: &mut UiTree,
            turn: &mut super::HostTurn<'_>,
        ) -> Result<(), oxiview_window::Error> {
            let kind = match event {
                WindowEvent::PointerMoved { .. } => {
                    self.moves += 1;
                    if self.moves == 2 {
                        self.phase = Phase::Early;
                        turn.scheduler.request_at(Duration::ZERO);
                    }
                    "pointer"
                }
                WindowEvent::Frame {
                    predicted_presentation_timestamp,
                    ..
                } => {
                    match self.phase {
                        Phase::Early => {
                            self.phase = Phase::Late(*predicted_presentation_timestamp);
                        }
                        Phase::Late(_) => self.phase = Phase::Done,
                        Phase::Idle | Phase::Done => {}
                    }
                    "frame"
                }
                WindowEvent::Resized { .. } => "resized",
                WindowEvent::ScaleFactorChanged { .. } => "scale",
                WindowEvent::CloseRequested => "close",
                _ => "other",
            };
            let _ = self.tx.send(Note::Turn {
                kind,
                viewport: turn.viewport,
                now: turn.now,
            });
            Ok(())
        }
        fn next_deadline(&self) -> Option<Duration> {
            match self.phase {
                Phase::Early => Some(ms(40)),
                Phase::Late(at) => Some(at),
                Phase::Idle | Phase::Done => None,
            }
        }
        fn before_paint(
            &mut self,
            _tree: &mut UiTree,
            viewport: Size,
            resized: bool,
            _timing: FrameTiming,
        ) -> Result<(), oxiview_window::Error> {
            let _ = self.tx.send(Note::Paint { viewport, resized });
            Ok(())
        }
        fn flush_platform(
            &mut self,
            _tree: &mut UiTree,
            _viewport: Size,
            commands: &mut Vec<PlatformCommand>,
        ) -> Result<(), oxiview_window::Error> {
            if !self.flushed {
                self.flushed = true;
                commands.push(PlatformCommand::Clipboard(ClipboardRequest::Write {
                    id: RequestId(7),
                    text: "host".into(),
                }));
            }
            Ok(())
        }
        fn should_close(&mut self, _tree: &mut UiTree) -> bool {
            let allow = self.allow_close.load(Ordering::SeqCst);
            let _ = self.tx.send(Note::Close(allow));
            allow
        }
    }
    fn logical() -> Size {
        Size::new(WIDTH, HEIGHT)
    }
    fn park(session: &Session) {
        session
            .driver
            .wait_until_blocked(session.id, WaitKind::Event)
            .unwrap();
    }
    fn drain(rx: &Receiver<Note>) {
        while rx.try_recv().is_ok() {}
    }
    fn turn(rx: &Receiver<Note>, kind: &'static str) -> (Size, Duration) {
        until(rx, |note| match note {
            Note::Turn {
                kind: found,
                viewport,
                now,
            } if found == kind => Some((viewport, now)),
            _ => None,
        })
    }
    fn painted(rx: &Receiver<Note>) -> (Size, bool) {
        until(rx, |note| match note {
            Note::Paint { viewport, resized } => Some((viewport, resized)),
            _ => None,
        })
    }
    fn prefs(rx: &Receiver<Note>) -> (Size, Option<SystemAppearance>, Option<SystemAppearance>) {
        until(rx, |note| match note {
            Note::Preferences {
                viewport,
                appearance,
                observed,
            } => Some((viewport, appearance, observed)),
            _ => None,
        })
    }
    #[test]
    fn declarative_view_renders_at_scale_and_follows_pointer_and_signal() {
        let red = [220, 32, 32, 255];
        let blue = [32, 64, 220, 255];
        let green = [32, 180, 64, 255];
        let (appearance_tx, appearance_rx) = mpsc::channel();
        let (click_tx, click_rx) = mpsc::channel();
        let window = AppWindow::try_view(config(), move |_context, tree| {
            let preferences = tree.preference_signals();
            Ok(node()
                .bind_style(move || {
                    let appearance = preferences.appearance()?;
                    let _ = appearance_tx.send(appearance);
                    let background = if appearance == Some(SystemAppearance::Dark) {
                        color(blue)
                    } else {
                        color(red)
                    };
                    Ok(cover(background))
                })
                .on_pointer(move |event, _tree, commands| {
                    if event.kind == PointerEventKind::Down {
                        commands.set_style(event.current_target, cover(color(green)));
                        let _ = click_tx.send(());
                    }
                }))
        });
        let mut session = Session::start(SystemPreferences::default(), window, None);
        assert_eq!(appearance_rx.recv_timeout(WAIT).unwrap(), None);
        park(&session);
        assert_eq!(pixel(&session.output, 1, 1), (8, 6, red));
        let token = session
            .driver
            .resize(
                session.id,
                PhysicalSize {
                    width: 16,
                    height: 12,
                },
                2.0,
            )
            .unwrap();
        assert_eq!(
            session.driver.wait_resize(session.id, token).unwrap(),
            ResizeOutcome::Acknowledged
        );
        assert_eq!(pixel(&session.output, 2, 2), (16, 12, red));
        session
            .driver
            .preferences_changed(
                session.id,
                SystemPreferences {
                    appearance: Some(SystemAppearance::Dark),
                    ..SystemPreferences::default()
                },
            )
            .unwrap();
        assert_eq!(
            appearance_rx.recv_timeout(WAIT).unwrap(),
            Some(SystemAppearance::Dark)
        );
        park(&session);
        session.driver.advance_to(ms(10)).unwrap();
        wait_color(&session.output, blue);
        session
            .driver
            .pointer_button(
                session.id,
                PointerButton::Primary,
                true,
                Point::new(1.0, 1.0),
                None,
            )
            .unwrap();
        click_rx.recv_timeout(WAIT).unwrap();
        park(&session);
        session.driver.advance_to(ms(20)).unwrap();
        wait_color(&session.output, green);
        assert_eq!(pixel(&session.output, 14, 10).2, green);
        session.shutdown().unwrap();
    }
    #[test]
    fn hosted_window_reports_lifecycle_resize_deadlines_and_deferred_close() {
        let (tx, rx) = mpsc::channel();
        let allow_close = Arc::new(AtomicBool::new(false));
        let allow = Arc::clone(&allow_close);
        let window = AppWindow::try_hosted(config(), move |_context, _tree| {
            Ok(Probe {
                tx,
                allow_close: allow,
                flushed: false,
                moves: 0,
                phase: Phase::Idle,
            })
        });
        let mut session = Session::start(
            SystemPreferences {
                appearance: Some(SystemAppearance::Dark),
                reduced_motion: Some(true),
                ..SystemPreferences::default()
            },
            window,
            Some(allow_close),
        );
        let (viewport, appearance, observed) = prefs(&rx);
        assert_eq!(viewport, logical());
        assert_eq!(appearance, Some(SystemAppearance::Dark));
        assert_eq!(observed, Some(SystemAppearance::Dark));
        assert_eq!(painted(&rx), (logical(), false));
        park(&session);
        assert_eq!(
            session.driver.clipboard_requests(session.id).unwrap(),
            vec![ClipboardRequest::Write {
                id: RequestId(7),
                text: "host".into(),
            }]
        );
        session
            .driver
            .preferences_changed(
                session.id,
                SystemPreferences {
                    appearance: Some(SystemAppearance::Light),
                    ..SystemPreferences::default()
                },
            )
            .unwrap();
        let (_, appearance, observed) = prefs(&rx);
        assert_eq!(appearance, Some(SystemAppearance::Light));
        assert_eq!(observed, Some(SystemAppearance::Light));
        park(&session);
        session
            .driver
            .pointer_moved(session.id, Point::new(1.0, 1.0), Some(ms(12)))
            .unwrap();
        assert_eq!(turn(&rx, "pointer"), (logical(), ms(12)));
        park(&session);
        session
            .driver
            .pointer_moved(session.id, Point::new(2.0, 2.0), Some(ms(5)))
            .unwrap();
        assert_eq!(turn(&rx, "pointer").1, ms(12), "backend time is monotonic");
        park(&session);
        session.driver.advance_to(ms(10)).unwrap();
        assert_eq!(
            turn(&rx, "frame"),
            (logical(), ms(12)),
            "early request_at beat next_deadline"
        );
        park(&session);
        session.driver.advance_to(ms(20)).unwrap();
        let _ = turn(&rx, "frame");
        park(&session);
        drain(&rx);
        let size = PhysicalSize {
            width: 8,
            height: 6,
        };
        let token = session.driver.resize(session.id, size, 2.0).unwrap();
        assert_eq!(painted(&rx), (Size::new(4.0, 3.0), true));
        assert_eq!(
            session.driver.wait_resize(session.id, token).unwrap(),
            ResizeOutcome::Acknowledged
        );
        let again = session.driver.resize(session.id, size, 2.0).unwrap();
        assert!(
            !painted(&rx).1,
            "unchanged logical viewport is not a resize"
        );
        assert_eq!(
            session.driver.wait_resize(session.id, again).unwrap(),
            ResizeOutcome::Acknowledged
        );
        session.driver.request_user_close(session.id).unwrap();
        assert!(!until(&rx, |note| match note {
            Note::Close(allow) => Some(allow),
            _ => None,
        }));
        park(&session);
        session
            .driver
            .pointer_moved(session.id, Point::new(1.0, 1.0), Some(ms(50)))
            .unwrap();
        assert_eq!(turn(&rx, "pointer").1, ms(50));
        session.shutdown().unwrap();
    }
    #[test]
    fn ui_error_preserves_the_retained_source() {
        let error = ui_error(oxiview_core::UiError::Closed);
        let oxiview_window::Error::Ui(source) = error else {
            panic!("ui error variant");
        };
        assert_eq!(
            source.to_string(),
            oxiview_core::UiError::Closed.to_string()
        );
    }
    fn wait_color(output: &HeadlessOutput, expected: [u8; 4]) {
        let deadline = Instant::now() + WAIT;
        loop {
            if let Ok(snapshot) = output.snapshot()
                && let Some(image) = snapshot.image.as_ref()
                && image.width() > 2
                && image.height() > 2
            {
                let start = (2 * image.width() as usize + 2) * 4;
                let sample: [u8; 4] = image.pixels()[start..start + 4].try_into().unwrap();
                if sample == expected {
                    return;
                }
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for color {expected:?}"
            );
            thread::yield_now();
        }
    }
}
