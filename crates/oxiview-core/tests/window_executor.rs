//! Window-owned local execution without a native window, timers, or manual polling.
// Fixture assertions and unwraps identify violated scheduling/lifetime contracts.

use oxiview_base::{NativeSurfaceHandle, Point, Size};
use oxiview_core::{
    Action, EditMode, Editable, NodeId, PointerEventKind, TextStyle, TextSystem, UiTree,
    editable_text, node,
};
use oxiview_platform::{
    Capabilities, DesktopCapabilities, FramePolicy, KeyCode, PhysicalSize, PlatformCommand,
    PointerButton, PointerCursor, ResizeToken, SystemPreferences, WindowEndpoint, WindowEvent,
    WindowId, WindowWake, WindowWaker,
};
use oxiview_reactive::{ReactiveError, Signal, signal, spawn_local};
use oxiview_style::{Edges, LayoutPatch, Length, Position, Style, StylePatch, Theme};
use oxiview_window::{
    Application, Error, FrameTiming, PaintedScene, PresentationOutcome, Presenter, Scheduler,
    WindowTask, WindowTurn, run_window,
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    future::Future,
    pin::Pin,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    task::{Context, Poll, Waker},
    time::Duration,
};

#[derive(Default)]
struct Observed {
    events: VecDeque<WindowEvent>,
    wake_pending: bool,
    closed: bool,
    requests: usize,
    frames: Vec<i32>,
    drops: Vec<&'static str>,
    wakes: usize,
    pointer_cursor_supported: bool,
    pointer_cursor_commands: Vec<PointerCursor>,
}
struct Notify(Arc<Mutex<Observed>>);
impl WindowWake for Notify {
    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the deterministic executor test"
    )]
    fn wake(&self) -> Result<(), oxiview_platform::Error> {
        let mut state = self.0.lock().unwrap();
        if state.closed {
            return Err(oxiview_platform::Error::WindowDestroyed);
        }
        state.wakes += 1;
        if !state.wake_pending {
            state.wake_pending = true;
            state.events.push_back(WindowEvent::Wake);
        }
        Ok(())
    }
}
#[derive(Default)]
struct Gate {
    ready: AtomicBool,
    polls: AtomicUsize,
    waker: Mutex<Option<Waker>>,
}
impl Gate {
    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the deterministic executor test"
    )]
    fn open(&self) {
        self.ready.store(true, Ordering::Release);
        if let Some(waker) = self.waker.lock().unwrap().as_ref() {
            waker.wake_by_ref();
        }
    }
}
struct WaitGate(Arc<Gate>);
impl Future for WaitGate {
    type Output = ();
    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the deterministic executor test"
    )]
    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        self.0.polls.fetch_add(1, Ordering::Relaxed);
        if self.0.ready.load(Ordering::Acquire) {
            Poll::Ready(())
        } else {
            *self.0.waker.lock().unwrap() = Some(context.waker().clone());
            Poll::Pending
        }
    }
}
struct Probe(&'static str, Arc<Mutex<Observed>>);
impl Drop for Probe {
    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the deterministic executor test"
    )]
    fn drop(&mut self) {
        self.1.lock().unwrap().drops.push(self.0);
    }
}
enum Step {
    Event(WindowEvent),
    Open(Arc<Gate>),
}
struct Endpoint {
    script: VecDeque<Step>,
    observed: Arc<Mutex<Observed>>,
}
impl Drop for Endpoint {
    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the deterministic executor test"
    )]
    fn drop(&mut self) {
        let mut observed = self.observed.lock().unwrap();
        observed.closed = true;
        observed.drops.push("endpoint");
    }
}
impl WindowEndpoint for Endpoint {
    fn id(&self) -> WindowId {
        WindowId::new(1)
    }
    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the deterministic executor test"
    )]
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            frame_policies: vec![oxiview_platform::FramePolicyKind::OnDemand],
            native_surface: false,
            native_child_views: false,
            underlay_surface: false,
            system_preferences: vec![],
            desktop: DesktopCapabilities {
                pointer_cursor: self.observed.lock().unwrap().pointer_cursor_supported,
                ..DesktopCapabilities::default()
            },
        }
    }
    fn now(&self) -> Duration {
        Duration::ZERO
    }
    fn waker(&self) -> WindowWaker {
        WindowWaker::new(Arc::new(Notify(Arc::clone(&self.observed))))
    }
    fn wait_event(&mut self) -> Result<WindowEvent, oxiview_platform::Error> {
        loop {
            if let Some(event) = self.poll_event()? {
                return Ok(event);
            }
            match self
                .script
                .pop_front()
                .ok_or(oxiview_platform::Error::EventChannelClosed)?
            {
                Step::Event(event) => return Ok(event),
                Step::Open(gate) => gate.open(),
            }
        }
    }

    #[expect(
        clippy::panic,
        reason = "the event-driven fixture must never wait on a timer"
    )]
    fn wait_event_until(
        &mut self,
        _: Duration,
    ) -> Result<Option<WindowEvent>, oxiview_platform::Error> {
        panic!("sleeping local tasks must not install polling deadlines")
    }
    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the deterministic executor test"
    )]
    fn poll_event(&mut self) -> Result<Option<WindowEvent>, oxiview_platform::Error> {
        let mut observed = self.observed.lock().unwrap();
        let event = observed.events.pop_front();
        if matches!(event, Some(WindowEvent::Wake)) {
            observed.wake_pending = false;
        }
        Ok(event)
    }
    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the deterministic executor test"
    )]
    fn request_frame(&mut self) -> Result<(), oxiview_platform::Error> {
        let mut observed = self.observed.lock().unwrap();
        observed.requests += 1;
        observed.events.push_back(WindowEvent::Frame {
            predicted_presentation_timestamp: Duration::from_millis(16),
            refresh_interval: Duration::from_millis(16),
        });
        Ok(())
    }
    fn set_frame_policy(&mut self, _: FramePolicy) -> Result<(), oxiview_platform::Error> {
        Ok(())
    }
    fn acknowledge_resize(&mut self, _: ResizeToken) -> Result<(), oxiview_platform::Error> {
        Ok(())
    }
    fn native_surface_handle(
        &mut self,
    ) -> Result<Option<NativeSurfaceHandle>, oxiview_platform::Error> {
        Ok(None)
    }
    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the deterministic executor test"
    )]
    fn request_close(&mut self) -> Result<(), oxiview_platform::Error> {
        self.observed
            .lock()
            .unwrap()
            .events
            .push_back(WindowEvent::Destroyed);
        Ok(())
    }
    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the deterministic executor test"
    )]
    fn flush_platform(
        &mut self,
        commands: Vec<PlatformCommand>,
    ) -> Result<(), oxiview_platform::Error> {
        let mut observed = self.observed.lock().unwrap();
        for command in commands {
            let PlatformCommand::SetPointerCursor(cursor) = command else {
                return Err(oxiview_platform::Error::OperationFailed(format!(
                    "unexpected platform command {command:?}"
                )));
            };
            assert!(observed.pointer_cursor_supported);
            observed.pointer_cursor_commands.push(cursor);
        }
        Ok(())
    }
}
struct Output(Arc<Mutex<Observed>>);
impl Drop for Output {
    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the deterministic executor test"
    )]
    fn drop(&mut self) {
        self.0.lock().unwrap().drops.push("presenter");
    }
}
impl Presenter for Output {
    fn configure(&mut self, _: PhysicalSize, _: f64, _: bool) -> Result<(), Error> {
        Ok(())
    }
    fn present(&mut self, _: &PaintedScene) -> Result<PresentationOutcome, Error> {
        Ok(PresentationOutcome::Presented)
    }
}
struct App {
    tree: UiTree,
    child: oxiview_core::NodeId,
    value: Signal<i32>,
    observed: Arc<Mutex<Observed>>,
}
impl Application for App {
    fn event(
        &mut self,
        event: &WindowEvent,
        scheduler: &mut Scheduler,
        _: &WindowWaker,
    ) -> Result<(), Error> {
        if matches!(
            event,
            WindowEvent::Key {
                code: KeyCode::Escape,
                pressed: true,
                ..
            }
        ) {
            self.tree.command_sender().remove(self.child)?;
        }
        let result = self
            .tree
            .dispatch(event, Size::new(200.0, 100.0), |_, _, _| {})?;
        if result.changed {
            scheduler.invalidate();
        }
        Ok(())
    }
    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the deterministic executor test"
    )]
    fn paint(
        &mut self,
        _: FrameTiming,
        _: PhysicalSize,
        scale: f64,
    ) -> Result<PaintedScene, Error> {
        self.observed.lock().unwrap().frames.push(self.value.get()?);
        Ok(self.tree.paint(Size::new(200.0, 100.0), scale)?)
    }
}
fn resize() -> WindowEvent {
    WindowEvent::Resized {
        display_sync: false,
        physical_size: PhysicalSize {
            width: 200,
            height: 100,
        },
        scale_factor: 1.0,
        predicted_presentation_timestamp: Duration::from_millis(16),
        refresh_interval: Duration::from_millis(16),
        token: ResizeToken::new(WindowId::new(1), 1),
    }
}

const EDITOR_CHILD_ACTION: &str = "test.editor-child";

enum CursorMutation {
    Enable,
    Disable,
    Remove,
    SetEditorDisabled(bool),
    ReplaceEditorText,
    BindEditorChildAction(bool),
    Update(Box<CursorUpdate>),
}

type CursorUpdate = dyn FnOnce(&mut CursorApp) -> Result<(), Error>;

struct CursorApp {
    tree: UiTree,
    disabled_parent: NodeId,
    enabled_control: NodeId,
    editor_parent: NodeId,
    editor_child: NodeId,
    editor: Editable,
    mutation: Rc<Cell<Option<CursorMutation>>>,
}

impl Application for CursorApp {
    fn event(
        &mut self,
        event: &WindowEvent,
        _: &mut Scheduler,
        _: &WindowWaker,
    ) -> Result<(), Error> {
        self.tree
            .dispatch(event, Size::new(200.0, 100.0), |pointer, _, commands| {
                if pointer.kind == PointerEventKind::Down && pointer.target == self.enabled_control
                {
                    commands.capture(self.enabled_control);
                }
                if pointer.kind == PointerEventKind::Move && pointer.buttons != 0 {
                    assert_eq!(pointer.target, self.enabled_control);
                }
            })?;
        Ok(())
    }

    fn paint(
        &mut self,
        _: FrameTiming,
        _: PhysicalSize,
        scale: f64,
    ) -> Result<PaintedScene, Error> {
        Ok(self.tree.paint(Size::new(200.0, 100.0), scale)?)
    }

    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the deterministic executor test"
    )]
    fn flush_platform(&mut self, _: &mut Vec<PlatformCommand>) -> Result<(), Error> {
        match self.mutation.take() {
            Some(CursorMutation::Enable) => self.tree.set_disabled(self.disabled_parent, false)?,
            Some(CursorMutation::Disable) => {
                self.tree
                    .command_sender()
                    .set_disabled(self.disabled_parent, true)?;
                self.tree
                    .flush_updates(Size::new(200.0, 100.0), |_, _, _| {})?;
            }
            Some(CursorMutation::Remove) => self.tree.remove(self.disabled_parent)?,
            Some(CursorMutation::SetEditorDisabled(disabled)) => {
                self.tree.set_disabled(self.editor_parent, disabled)?;
            }
            Some(CursorMutation::ReplaceEditorText) => {
                let model = self.editor.editor();
                let end = model.borrow().source().len();
                model
                    .borrow_mut()
                    .replace(0..end, "New name", Duration::ZERO)
                    .unwrap();
                assert!(self.tree.refresh_editor(self.editor.node().unwrap())?);
            }
            Some(CursorMutation::BindEditorChildAction(bind)) => self.tree.set_activation_action(
                self.editor_child,
                bind.then(|| EDITOR_CHILD_ACTION.into()),
            )?,
            Some(CursorMutation::Update(update)) => update(self)?,
            None => {}
        }
        Ok(())
    }
}

struct CursorWindow {
    task: WindowTask<'static>,
    observed: Arc<Mutex<Observed>>,
    mutation: Rc<Cell<Option<CursorMutation>>>,
}

impl CursorWindow {
    fn start(supported: bool) -> Result<Self, Error> {
        Self::new(supported)?.send(resize())
    }

    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the deterministic executor test"
    )]
    fn new(supported: bool) -> Result<Self, Error> {
        let observed = Arc::new(Mutex::new(Observed {
            pointer_cursor_supported: supported,
            ..Observed::default()
        }));
        let mutation = Rc::new(Cell::new(None));
        let endpoint = Endpoint {
            script: VecDeque::new(),
            observed: Arc::clone(&observed),
        };
        let task = WindowTask::new(Box::new(endpoint), |_| {
            let style = |left| {
                let mut style = Style::default();
                style.layout.position = Position::Absolute;
                style.layout.inset.left = Length::Points(left);
                style.layout.inset.top = Length::Points(0.0);
                style.layout.width = Length::Points(40.0);
                style.layout.height = Length::Points(40.0);
                style
            };
            let mut tree = UiTree::new()?;
            let disabled_parent = tree.append(tree.root(), style(0.0))?;
            let child = tree.append(disabled_parent, style(0.0))?;
            tree.set_disabled(disabled_parent, true)?;
            let enabled_control = tree.append(tree.root(), style(60.0))?;
            let mut fonts = TextSystem::without_system_fonts();
            fonts
                .register_font(
                    include_bytes!("../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec(),
                )
                .unwrap();
            tree.set_text_system(Rc::new(RefCell::new(fonts)));
            let editor_parent = tree.append(tree.root(), style(120.0))?;
            let parent_action = "test.editor-parent";
            tree.register_action(
                editor_parent,
                Action::new(parent_action, "Editor parent action"),
                |_, _, _| {},
            )?;
            tree.set_activation_action(editor_parent, Some(parent_action.into()))?;
            let editor = Editable::new("Studio", EditMode::SingleLine);
            let mut editor_style = style(0.0);
            editor_style.layout.padding = Edges::all(Length::Points(8.0));
            let mut child_style = style(14.0);
            child_style.layout.width = Length::Points(16.0);
            let field = tree.mount(
                editor_parent,
                editable_text(
                    editor.clone(),
                    TextStyle {
                        family: Some("Noto Sans".into()),
                        ..TextStyle::default()
                    },
                )
                .style(editor_style),
            )?;
            let field_child = tree.append(field, child_style)?;
            tree.register_action(
                field_child,
                Action::new(EDITOR_CHILD_ACTION, "Editor child action"),
                |_, _, _| {},
            )?;
            tree.layout(Size::new(200.0, 100.0))?;
            assert_eq!(tree.hit_test(Point::new(5.0, 5.0))?, Some(child));
            assert_eq!(tree.hit_test(Point::new(125.0, 5.0))?, Some(field));
            assert_eq!(tree.hit_test(Point::new(135.0, 5.0))?, Some(field_child));
            Ok((
                Box::new(CursorApp {
                    tree,
                    disabled_parent,
                    enabled_control,
                    editor_parent,
                    editor_child: field_child,
                    editor,
                    mutation: Rc::clone(&mutation),
                }),
                Box::new(Output(Arc::clone(&observed))),
            ))
        })?;
        Ok(Self {
            task,
            observed,
            mutation,
        })
    }

    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the deterministic executor test"
    )]
    fn send(mut self, event: WindowEvent) -> Result<Self, Error> {
        self.observed.lock().unwrap().events.push_back(event);
        loop {
            match self.task.poll()? {
                WindowTurn::Progress(task) => self.task = task,
                WindowTurn::Idle { window, .. } => {
                    self.task = window;
                    return Ok(self);
                }
                WindowTurn::Finished => {
                    return Err(Error::Application("cursor test window closed early".into()));
                }
            }
        }
    }

    fn move_to(self, x: f64) -> Result<Self, Error> {
        self.send(WindowEvent::PointerMoved {
            position: Point::new(x, 5.0),
            timestamp: Duration::ZERO,
        })
    }

    fn update(
        self,
        update: impl FnOnce(&mut CursorApp) -> Result<(), Error> + 'static,
    ) -> Result<Self, Error> {
        self.mutation
            .set(Some(CursorMutation::Update(Box::new(update))));
        self.send(WindowEvent::Wake)
    }

    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the deterministic executor test"
    )]
    fn assert_cursor_commands(&self, expected: &[PointerCursor]) {
        let commands = self
            .observed
            .lock()
            .unwrap()
            .pointer_cursor_commands
            .clone();
        assert_eq!(commands, expected);
    }
}

#[test]
fn pointer_cursor_is_published_on_editor_hover_without_clicking() -> Result<(), Error> {
    use PointerCursor::{Default, Hand, NotAllowed, Text};

    // The editor takes priority over its actionable parent.
    let window = CursorWindow::start(true)?.move_to(125.0)?;
    window.assert_cursor_commands(&[Text]);
    let window = window.move_to(65.0)?.move_to(135.0)?;
    window.assert_cursor_commands(&[Text, Default, Text]);

    window.mutation.set(Some(CursorMutation::ReplaceEditorText));
    let window = window.send(WindowEvent::Wake)?;
    window.assert_cursor_commands(&[Text, Default, Text]);

    // Binding the hovered child gives it priority over the editor.
    window
        .mutation
        .set(Some(CursorMutation::BindEditorChildAction(true)));
    let window = window.send(WindowEvent::Wake)?;
    window.assert_cursor_commands(&[Text, Default, Text, Hand]);

    window
        .mutation
        .set(Some(CursorMutation::SetEditorDisabled(true)));
    let window = window.send(WindowEvent::Wake)?;
    window.assert_cursor_commands(&[Text, Default, Text, Hand, NotAllowed]);
    window
        .mutation
        .set(Some(CursorMutation::SetEditorDisabled(false)));
    let window = window.send(WindowEvent::Wake)?;
    window.assert_cursor_commands(&[Text, Default, Text, Hand, NotAllowed, Hand]);

    window
        .mutation
        .set(Some(CursorMutation::BindEditorChildAction(false)));
    let window = window.send(WindowEvent::Wake)?;
    window.assert_cursor_commands(&[Text, Default, Text, Hand, NotAllowed, Hand, Text]);

    let window = window.send(WindowEvent::PointerLeft {
        timestamp: Duration::ZERO,
    })?;
    window.assert_cursor_commands(&[Text, Default, Text, Hand, NotAllowed, Hand, Text, Default]);
    Ok(())
}

#[test]
fn pointer_cursor_follows_geometric_hit_during_capture() -> Result<(), Error> {
    use PointerCursor::{Default, NotAllowed, Text};
    let first = CursorWindow::start(true)?
        .move_to(65.0)?
        .send(WindowEvent::PointerButton {
            button: PointerButton::Primary,
            pressed: true,
            position: Point::new(65.0, 5.0),
            timestamp: Duration::ZERO,
        })?;
    first.assert_cursor_commands(&[]);
    let first = first.move_to(5.0)?.move_to(8.0)?.move_to(125.0)?;
    first.assert_cursor_commands(&[NotAllowed, Text]);
    let first = first.send(WindowEvent::PointerLeft {
        timestamp: Duration::ZERO,
    })?;
    first.assert_cursor_commands(&[NotAllowed, Text, Default]);
    let first = first.move_to(5.0)?.move_to(65.0)?;
    first.assert_cursor_commands(&[NotAllowed, Text, Default, NotAllowed, Default]);
    Ok(())
}

#[test]
fn pointer_cursor_handles_stationary_mutations_and_window_lifecycle() -> Result<(), Error> {
    use PointerCursor::{Default, NotAllowed, Text};
    let window = CursorWindow::start(true)?.move_to(5.0)?;
    window.assert_cursor_commands(&[NotAllowed]);
    window.mutation.set(Some(CursorMutation::Enable));
    let window = window.send(WindowEvent::Wake)?;
    window.assert_cursor_commands(&[NotAllowed, Default]);
    window.mutation.set(Some(CursorMutation::Disable));
    let window = window.send(WindowEvent::Wake)?;
    window.assert_cursor_commands(&[NotAllowed, Default, NotAllowed]);

    let window = window
        .move_to(125.0)?
        .send(WindowEvent::ActivationChanged {
            active: false,
            timestamp: Duration::ZERO,
        })?
        .move_to(125.0)?
        .send(WindowEvent::ActivationChanged {
            active: true,
            timestamp: Duration::ZERO,
        })?;
    window.assert_cursor_commands(&[NotAllowed, Default, NotAllowed, Text, Default]);
    let window = window.move_to(5.0)?.send(WindowEvent::VisibilityChanged {
        visible: false,
        timestamp: Duration::ZERO,
    })?;
    window.assert_cursor_commands(&[
        NotAllowed, Default, NotAllowed, Text, Default, NotAllowed, Default,
    ]);
    let window = window
        .send(WindowEvent::VisibilityChanged {
            visible: true,
            timestamp: Duration::ZERO,
        })?
        .move_to(5.0)?;
    window.mutation.set(Some(CursorMutation::Remove));
    let window = window.send(WindowEvent::Wake)?;
    window.assert_cursor_commands(&[
        NotAllowed, Default, NotAllowed, Text, Default, NotAllowed, Default, NotAllowed, Default,
    ]);
    Ok(())
}

#[test]
fn pointer_cursor_stays_with_its_window_on_a_shared_thread() -> Result<(), Error> {
    use PointerCursor::{Default, NotAllowed, Text};
    let first = CursorWindow::start(true)?.move_to(125.0)?;
    let peer = CursorWindow::start(true)?.move_to(65.0)?;
    first.assert_cursor_commands(&[Text]);
    peer.assert_cursor_commands(&[]);
    let peer = peer.move_to(5.0)?;
    peer.assert_cursor_commands(&[NotAllowed]);

    let observed = Arc::clone(&first.observed);
    observed
        .lock()
        .unwrap()
        .events
        .push_back(WindowEvent::CloseRequested);
    let WindowTurn::Progress(closing) = first.task.poll()? else {
        return Err(Error::Application(
            "cursor test did not process close request".into(),
        ));
    };
    assert!(matches!(closing.poll()?, WindowTurn::Finished));
    assert_eq!(
        observed.lock().unwrap().pointer_cursor_commands,
        [Text, Default]
    );
    let peer = peer.send(WindowEvent::Wake)?;
    peer.assert_cursor_commands(&[NotAllowed]);

    CursorWindow::start(false)?
        .move_to(5.0)?
        .move_to(125.0)?
        .assert_cursor_commands(&[]);
    Ok(())
}

#[test]
fn pointer_cursor_requires_a_registered_retained_tree() -> Result<(), Error> {
    let window = CursorWindow::new(true)?.move_to(5.0)?;
    window.assert_cursor_commands(&[]);
    let window = window.send(resize())?;
    window.assert_cursor_commands(&[PointerCursor::NotAllowed]);
    Ok(())
}

#[test]
fn stationary_cursor_follows_style_and_theme_changes_in_a_passive_tree()
-> Result<(), Box<dyn std::error::Error>> {
    use PointerCursor::{ColResize, Default, Grab, Hand, RowResize};
    let window = CursorWindow::start(true)?
        .update(|app| {
            // Leave only passive nodes so cursor publication depends entirely on style.
            app.tree.remove(app.disabled_parent)?;
            app.tree.remove(app.editor_parent)?;
            let mut shell = app.tree.style(app.enabled_control)?.clone();
            shell.cursor = Some(Hand);
            app.tree.set_style(app.enabled_control, shell)?;
            app.tree.mount(
                app.enabled_control,
                node().theme_type("slot").style_patch(StylePatch {
                    layout: LayoutPatch {
                        width: Some(Length::Points(20.0)),
                        height: Some(Length::Points(20.0)),
                        ..LayoutPatch::default()
                    },
                    ..StylePatch::default()
                }),
            )?;
            app.tree.layout(Size::new(200.0, 100.0))?;
            Ok(())
        })?
        .move_to(65.0)?;
    window.assert_cursor_commands(&[Hand]);

    let fallback = Theme::from_toml("version=1\n[rules.slot]\ncursor='row-resize'")?;
    let mut window = window.update(move |app| {
        app.tree.set_theme_fallback(fallback)?;
        Ok(())
    })?;
    let mut expected = vec![Hand, RowResize];
    window.assert_cursor_commands(&expected);
    for (declaration, cursor) in [("grab", Grab), ("default", Default), ("auto", Hand)] {
        let theme = Theme::from_toml(&format!("version=1\n[rules.slot]\ncursor='{declaration}'"))?;
        window = window.update(move |app| {
            app.tree.set_theme(theme)?;
            Ok(())
        })?;
        expected.push(cursor);
        window.assert_cursor_commands(&expected);
    }
    let window = window.update(|app| {
        let mut shell = app.tree.style(app.enabled_control)?.clone();
        shell.cursor = Some(ColResize);
        app.tree.set_style(app.enabled_control, shell)?;
        Ok(())
    })?;
    window.assert_cursor_commands(&[Hand, RowResize, Grab, Default, Hand, ColResize]);
    Ok(())
}

#[test]
fn editor_cursor_uses_its_own_style_and_yields_to_a_disabled_ancestor() -> Result<(), Error> {
    use PointerCursor::{Crosshair, NotAllowed, Text};
    let window = CursorWindow::start(true)?.move_to(135.0)?;
    window.assert_cursor_commands(&[Text]);
    let window = window.update(|app| {
        let field = app.editor.node().unwrap();
        let mut style = app.tree.style(field)?.clone();
        style.cursor = Some(Crosshair);
        app.tree.set_style(field, style)?;
        Ok(())
    })?;
    window.assert_cursor_commands(&[Text, Crosshair]);
    let window = window.update(|app| {
        app.tree.set_disabled(app.editor_parent, true)?;
        Ok(())
    })?;
    window.assert_cursor_commands(&[Text, Crosshair, NotAllowed]);
    Ok(())
}

#[test]
fn retained_frame_demand_stays_with_its_window_on_a_shared_thread() -> Result<(), Error> {
    struct Retained(UiTree);

    impl Application for Retained {
        fn event(
            &mut self,
            event: &WindowEvent,
            _: &mut Scheduler,
            _: &WindowWaker,
        ) -> Result<(), Error> {
            if matches!(event, WindowEvent::PointerMoved { .. }) {
                use oxiview_style::motion::{Easing, MotionSpec};
                let root = self.0.root();
                let mut target = self.0.style(root)?.clone();
                target.opacity = 0.0;
                self.0.transition_style(
                    root,
                    target,
                    MotionSpec::Timed {
                        duration: Duration::from_millis(20),
                        easing: Easing::Linear,
                    },
                )?;
            }
            Ok(())
        }

        fn paint(
            &mut self,
            _: FrameTiming,
            _: PhysicalSize,
            scale: f64,
        ) -> Result<PaintedScene, Error> {
            Ok(self.0.paint(Size::new(200.0, 100.0), scale)?)
        }
    }

    fn progress(window: WindowTask<'_>) -> Result<WindowTask<'_>, Error> {
        let WindowTurn::Progress(window) = window.poll()? else {
            panic!("expected a window event");
        };
        Ok(window)
    }

    let start = || -> Result<_, Error> {
        let observed = Arc::new(Mutex::new(Observed::default()));
        observed.lock().unwrap().events.push_back(resize());
        let endpoint = Endpoint {
            script: VecDeque::new(),
            observed: Arc::clone(&observed),
        };
        let window = WindowTask::new(Box::new(endpoint), |_| {
            Ok((
                Box::new(Retained(UiTree::new()?)),
                Box::new(Output(Arc::clone(&observed))),
            ))
        })?;
        Ok((progress(window)?, observed))
    };

    let (first, first_events) = start()?;
    let (peer, peer_events) = start()?;
    first_events
        .lock()
        .unwrap()
        .events
        .push_back(WindowEvent::PointerMoved {
            position: Point::new(1.0, 1.0),
            timestamp: Duration::from_millis(16),
        });
    let first = progress(first)?;
    assert!(matches!(
        peer.poll()?,
        WindowTurn::Idle { timeout: None, .. }
    ));
    let _first = progress(first)?;
    assert_eq!(first_events.lock().unwrap().requests, 1);
    assert_eq!(peer_events.lock().unwrap().requests, 0);
    Ok(())
}

fn move_to(x: f64, millis: u64) -> Step {
    Step::Event(WindowEvent::PointerMoved {
        position: Point::new(x, 5.0),
        timestamp: Duration::from_millis(millis),
    })
}
#[expect(
    clippy::unwrap_used,
    reason = "a failed scripted operation invalidates the deterministic executor test"
)]
fn run_deferred_drawable(
    script: VecDeque<Step>,
    expected: &[i32],
    requests: usize,
) -> Result<(), Error> {
    use std::task::Poll;
    struct Waiting(Rc<Cell<bool>>);
    impl Presenter for Waiting {
        fn prepare_frame(&mut self, _: &WindowWaker) -> Result<Poll<()>, Error> {
            Ok(if self.0.get() {
                Poll::Ready(())
            } else {
                Poll::Pending
            })
        }
        fn configure(&mut self, _: PhysicalSize, _: f64, _: bool) -> Result<(), Error> {
            Ok(())
        }
        fn present(&mut self, _: &PaintedScene) -> Result<PresentationOutcome, Error> {
            Ok(PresentationOutcome::Presented)
        }
    }
    struct Values {
        latest: i32,
        ready: Rc<Cell<bool>>,
        seen: Arc<Mutex<Observed>>,
        tree: UiTree,
    }
    impl Application for Values {
        fn event(
            &mut self,
            event: &WindowEvent,
            scheduler: &mut Scheduler,
            _: &WindowWaker,
        ) -> Result<(), Error> {
            assert_ne!(
                event,
                &WindowEvent::PresentationReady,
                "renderer notifications are private to the loop"
            );
            if let WindowEvent::PointerMoved { position, .. } = event {
                self.latest = position.x() as i32;
                self.ready.set(self.latest == 20);
                scheduler.invalidate();
            }
            Ok(())
        }
        #[expect(
            clippy::unwrap_used,
            reason = "a failed scripted operation invalidates the deterministic executor test"
        )]
        fn paint(
            &mut self,
            _: FrameTiming,
            _: PhysicalSize,
            scale: f64,
        ) -> Result<PaintedScene, Error> {
            self.seen.lock().unwrap().frames.push(self.latest);
            Ok(self.tree.paint(Size::new(200.0, 100.0), scale)?)
        }
        #[expect(
            clippy::unwrap_used,
            reason = "a failed scripted operation invalidates the deterministic executor test"
        )]
        fn frame_submitted(&mut self, frame: oxiview_window::FrameSubmission) {
            if frame.timing.kind == oxiview_window::FrameKind::Vsync {
                assert_eq!(
                    frame.latency.unwrap().input_capture_timestamp,
                    Duration::from_millis(1)
                );
            }
        }
    }
    let observed = Arc::new(Mutex::new(Observed::default()));
    let endpoint = Endpoint {
        script,
        observed: observed.clone(),
    };
    let ready = Rc::new(Cell::new(false));
    run_window(Box::new(endpoint), |_| {
        Ok((
            Values {
                latest: 0,
                ready: ready.clone(),
                tree: UiTree::new()?,
                seen: observed.clone(),
            },
            Waiting(ready),
        ))
    })?;
    let state = observed.lock().unwrap();
    assert_eq!(state.frames, expected);
    assert_eq!(state.requests, requests);
    Ok(())
}

#[test]
fn pending_drawable_keeps_dispatching_input_and_paints_the_latest_value_once() -> Result<(), Error>
{
    run_deferred_drawable(
        VecDeque::from([
            Step::Event(resize()),
            move_to(10.0, 1),
            move_to(20.0, 2),
            Step::Event(WindowEvent::PresentationReady),
            Step::Event(WindowEvent::PresentationReady),
            Step::Event(WindowEvent::Destroyed),
        ]),
        &[0, 20],
        1,
    )
}

#[test]
fn resize_suspension_and_close_retire_deferred_slots() -> Result<(), Error> {
    let mut minimized = resize();
    if let WindowEvent::Resized { physical_size, .. } = &mut minimized {
        *physical_size = PhysicalSize {
            width: 0,
            height: 0,
        };
    }
    run_deferred_drawable(
        VecDeque::from([
            Step::Event(resize()),
            move_to(10.0, 1),
            Step::Event(minimized),
            Step::Event(WindowEvent::PresentationReady),
            Step::Event(resize()),
            Step::Event(WindowEvent::PresentationReady),
            move_to(30.0, 3),
            Step::Event(WindowEvent::CloseRequested),
        ]),
        &[0, 10],
        2,
    )
}

#[test]
fn window_automatically_runs_woken_tasks_and_disposes_node_and_window_tasks() {
    let observed = Arc::new(Mutex::new(Observed::default()));
    let initial_gate = Arc::new(Gate::default());
    let node_gate = Arc::new(Gate::default());
    let window_gate = Arc::new(Gate::default());
    let saved_window_signal = Rc::new(Cell::new(None::<Signal<i32>>));
    let saved_node_signal = Rc::new(Cell::new(None::<Signal<i32>>));
    let script = task_lifecycle_script(Arc::clone(&initial_gate));
    let endpoint = Endpoint {
        script,
        observed: Arc::clone(&observed),
    };
    let state = Arc::clone(&observed);
    let task_gate = Arc::clone(&initial_gate);
    let never_gate = Arc::clone(&window_gate);
    let handler_gate = Arc::clone(&node_gate);
    let signal_slot = Rc::clone(&saved_window_signal);
    let node_signal_slot = Rc::clone(&saved_node_signal);
    run_window(Box::new(endpoint), move |_| {
        let value = signal(0)?;
        signal_slot.set(Some(value));
        let probe = Probe("window_task", Arc::clone(&state));
        spawn_local(async move {
            WaitGate(never_gate).await;
            drop(probe);
            Ok(())
        })?;
        let mut tree = UiTree::new()?;
        let task_state = Arc::clone(&state);
        let child = tree.mount(
            tree.root(),
            node()
                .on_mount(move |_| {
                    spawn_local(async move {
                        WaitGate(task_gate).await;
                        value.set(42)?;
                        Ok(())
                    })
                    .unwrap();
                })
                .bind_style(move || {
                    let mut style = Style::default();
                    style.layout.position = Position::Absolute;
                    style.layout.width = Length::Points(80.0 + f64::from(value.get()?));
                    style.layout.height = Length::Points(40.0);
                    Ok(style)
                })
                .on_pointer(move |event, _, _| {
                    if event.kind == PointerEventKind::Down {
                        node_signal_slot.set(Some(signal(7).unwrap()));
                        let gate = Arc::clone(&handler_gate);
                        let probe = Probe("node_task", Arc::clone(&task_state));
                        spawn_local(async move {
                            WaitGate(gate).await;
                            drop(probe);
                            Ok(())
                        })
                        .unwrap();
                    }
                }),
        )?;
        Ok((
            App {
                tree,
                child,
                value,
                observed: Arc::clone(&state),
            },
            Output(state),
        ))
    })
    .unwrap();
    let state = observed.lock().unwrap();
    assert_eq!(state.frames, vec![0, 42, 42]);
    assert_eq!(state.requests, 2);
    assert_eq!(initial_gate.polls.load(Ordering::Relaxed), 2);
    assert_eq!(node_gate.polls.load(Ordering::Relaxed), 1);
    assert_eq!(window_gate.polls.load(Ordering::Relaxed), 1);
    assert_eq!(
        state.drops,
        vec!["node_task", "window_task", "presenter", "endpoint"]
    );
    assert_eq!(
        saved_window_signal.get().unwrap().get(),
        Err(ReactiveError::Disposed)
    );
    assert_eq!(
        saved_node_signal.get().unwrap().get(),
        Err(ReactiveError::Disposed)
    );
    let wakes = state.wakes;
    drop(state);
    node_gate.open();
    window_gate.open();
    assert_eq!(observed.lock().unwrap().wakes, wakes);
}

fn task_lifecycle_script(initial_gate: Arc<Gate>) -> VecDeque<Step> {
    VecDeque::from([
        Step::Event(resize()),
        Step::Open(initial_gate),
        Step::Event(WindowEvent::PointerButton {
            button: PointerButton::Primary,
            pressed: true,
            position: Point::new(10.0, 10.0),
            timestamp: Duration::ZERO,
        }),
        Step::Event(WindowEvent::Wake),
        Step::Event(WindowEvent::Wake),
        Step::Event(WindowEvent::Wake),
        Step::Event(WindowEvent::Key {
            code: KeyCode::Escape,
            logical: KeyCode::Escape.us_logical_key(),
            modifiers: Default::default(),
            pressed: true,
            repeat: false,
            timestamp: Duration::ZERO,
        }),
        Step::Event(WindowEvent::Wake),
        Step::Event(WindowEvent::Destroyed),
    ])
}

#[test]
fn interleaved_window_tasks_isolate_signals_and_local_work() -> Result<(), Error> {
    #[derive(Clone, Default)]
    struct ScopedApp {
        observed: Arc<Mutex<Observed>>,
        gate: Arc<Gate>,
        value: Rc<Cell<Option<Signal<i32>>>>,
    }
    impl ScopedApp {
        fn start(&self) -> Result<WindowTask<'static>, Error> {
            self.send(WindowEvent::RedrawRequested);
            let endpoint = Endpoint {
                script: VecDeque::new(),
                observed: Arc::clone(&self.observed),
            };
            WindowTask::new(Box::new(endpoint), |_| {
                Ok((
                    Box::new(self.clone()),
                    Box::new(Output(Arc::clone(&self.observed))),
                ))
            })
        }

        fn send(&self, event: WindowEvent) {
            self.observed.lock().unwrap().events.push_back(event);
        }
    }
    impl Application for ScopedApp {
        fn event(
            &mut self,
            event: &WindowEvent,
            _: &mut Scheduler,
            _: &WindowWaker,
        ) -> Result<(), Error> {
            if *event == WindowEvent::RedrawRequested {
                let value = signal(0)?;
                self.value.set(Some(value));
                let gate = Arc::clone(&self.gate);
                spawn_local(async move {
                    WaitGate(gate).await;
                    value.set(1)
                })?;
            }
            Ok(())
        }

        fn paint(
            &mut self,
            _: FrameTiming,
            _: PhysicalSize,
            _: f64,
        ) -> Result<PaintedScene, Error> {
            panic!("a suspended window must not paint")
        }
    }

    fn advance(window: WindowTask<'_>) -> Result<WindowTask<'_>, Error> {
        let WindowTurn::Progress(window) = window.poll()? else {
            panic!("expected the window to process a queued event");
        };
        Ok(window)
    }

    let first = ScopedApp::default();
    let peer = ScopedApp::default();
    let first_window = first.start()?;
    let peer_window = peer.start()?;
    let first_window = advance(first_window)?;
    let peer_window = advance(peer_window)?;
    let first_value = first.value.get().unwrap();
    let peer_value = peer.value.get().unwrap();

    let first_window = advance(first_window)?;
    assert_eq!(first.gate.polls.load(Ordering::Relaxed), 1);
    assert_eq!(peer.gate.polls.load(Ordering::Relaxed), 0);
    let peer_window = advance(peer_window)?;
    assert_eq!(peer.gate.polls.load(Ordering::Relaxed), 1);

    first.send(WindowEvent::Destroyed);
    assert!(matches!(first_window.poll()?, WindowTurn::Finished));
    assert_eq!(first_value.get(), Err(ReactiveError::Disposed));
    assert_eq!(peer_value.get(), Ok(0));

    peer.gate.open();
    let peer_window = advance(peer_window)?;
    assert_eq!(peer.gate.polls.load(Ordering::Relaxed), 2);
    assert_eq!(peer_value.get(), Ok(1));

    peer.send(WindowEvent::Destroyed);
    assert!(matches!(peer_window.poll()?, WindowTurn::Finished));
    assert_eq!(peer_value.get(), Err(ReactiveError::Disposed));
    Ok(())
}

#[test]
fn a_failed_local_task_uses_normal_window_error_cleanup() {
    let observed = Arc::new(Mutex::new(Observed::default()));
    let endpoint = Endpoint {
        script: VecDeque::new(),
        observed: Arc::clone(&observed),
    };
    let signal_slot = Rc::new(Cell::new(None::<Signal<i32>>));
    let saved = Rc::clone(&signal_slot);
    let state = Arc::clone(&observed);
    let result = run_window(Box::new(endpoint), move |_| {
        let value = signal(0)?;
        saved.set(Some(value));
        spawn_local(async { Err(ReactiveError::User("task failed".into())) })?;
        let tree = UiTree::new()?;
        let child = tree.root();
        Ok((
            App {
                tree,
                child,
                value,
                observed: Arc::clone(&state),
            },
            Output(state),
        ))
    });
    assert!(
        matches!(result, Err(Error::Reactive(ReactiveError::User(message))) if message == "task failed")
    );
    assert_eq!(
        signal_slot.get().unwrap().get(),
        Err(ReactiveError::Disposed)
    );
    assert_eq!(
        observed.lock().unwrap().drops,
        vec!["presenter", "endpoint"]
    );
}

fn window_with_startup_task(
    observed: &Arc<Mutex<Observed>>,
    gate: &Arc<Gate>,
    fail_preferences: bool,
) -> Result<WindowTask<'static>, Error> {
    struct StartupApp {
        _probe: Probe,
        fail_preferences: bool,
    }
    impl Application for StartupApp {
        fn initialize_preferences(&mut self, _: SystemPreferences) -> Result<(), Error> {
            if self.fail_preferences {
                return Err(Error::Application("initial preferences failed".into()));
            }
            Ok(())
        }
        fn event(
            &mut self,
            _: &WindowEvent,
            _: &mut Scheduler,
            _: &WindowWaker,
        ) -> Result<(), Error> {
            Err(Error::Application("unexpected event".into()))
        }
        fn paint(
            &mut self,
            _: FrameTiming,
            _: PhysicalSize,
            _: f64,
        ) -> Result<PaintedScene, Error> {
            Err(Error::Application("unexpected paint".into()))
        }
    }

    let endpoint = Endpoint {
        script: VecDeque::new(),
        observed: Arc::clone(observed),
    };
    WindowTask::new(Box::new(endpoint), |_| {
        let task = Probe("task", Arc::clone(observed));
        let gate = Arc::clone(gate);
        spawn_local(async move {
            WaitGate(gate).await;
            drop(task);
            Ok(())
        })?;
        Ok((
            Box::new(StartupApp {
                _probe: Probe("application", Arc::clone(observed)),
                fail_preferences,
            }),
            Box::new(Output(Arc::clone(observed))),
        ))
    })
}

#[test]
fn preference_initialization_error_cancels_factory_task_before_window_state_drops() {
    let observed = Arc::new(Mutex::new(Observed::default()));
    let gate = Arc::new(Gate::default());

    let result = window_with_startup_task(&observed, &gate, true);
    assert!(
        matches!(result, Err(Error::Application(message)) if message == "initial preferences failed")
    );
    assert_eq!(gate.polls.load(Ordering::Relaxed), 0);
    let observed = observed.lock().unwrap();
    assert_eq!(observed.wakes, 1);
    assert_eq!(
        observed.drops,
        ["task", "presenter", "application", "endpoint"]
    );
}

#[test]
fn dropping_initialized_window_before_running_cancels_its_pending_task() -> Result<(), Error> {
    let observed = Arc::new(Mutex::new(Observed::default()));
    let gate = Arc::new(Gate::default());

    let window = window_with_startup_task(&observed, &gate, false)?;
    assert_eq!(gate.polls.load(Ordering::Relaxed), 1);
    assert!(observed.lock().unwrap().drops.is_empty());
    drop(window);
    assert_eq!(
        observed.lock().unwrap().drops,
        ["task", "application", "presenter", "endpoint"]
    );
    Ok(())
}
