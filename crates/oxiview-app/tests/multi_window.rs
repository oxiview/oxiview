//! End-to-end runner tests without native windows.

use oxiview_app::{
    AppContext, AppError, AppWindow, HeadlessOutput, WindowOpen, WindowOpenError,
    run_headless_multi_window,
};
use oxiview_base::{Point, Size};
use oxiview_platform::{
    DesktopCapabilities, FramePolicyKind, PhysicalSize, WindowAttributes, WindowEvent, WindowId,
    WindowWaker,
};
use oxiview_platform_headless::{Driver, HeadlessPlatform};
use oxiview_scene::{NodeKind, Scene};
use oxiview_window::{
    Application, Error, FrameKind, FrameSubmission, FrameTiming, PaintedScene, Scheduler,
};
use std::{
    cell::Cell,
    rc::Rc,
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, JoinHandle, ThreadId},
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(5);
const INTERVAL: Duration = Duration::from_millis(10);
const DEADLINE: Duration = Duration::from_millis(25);

thread_local! {
    static LOCAL: Rc<Cell<u32>> = Rc::default();
}

fn config(width: f64) -> WindowAttributes {
    WindowAttributes {
        title: format!("Window {width}"),
        logical_size: Size::new(width, 6.0),
        resize_timeout: Duration::from_secs(1),
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "a failed scripted operation invalidates the multi-window test"
)]
fn empty_scene() -> PaintedScene {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Opacity(1.0)).unwrap();
    PaintedScene {
        scene,
        root,
        native_views: Default::default(),
        underlay: None,
    }
}

#[derive(Debug, PartialEq)]
enum Activity {
    Pointer,
    Wake,
    Frame(FrameKind, PhysicalSize, Duration),
    Destroyed,
}

struct Boot {
    context: AppContext,
    thread: ThreadId,
    sequence: u32,
}

#[derive(Clone)]
struct Log {
    boot: Sender<Boot>,
    events: Sender<(WindowId, Activity)>,
}

impl Log {
    fn new() -> (Self, Receiver<Boot>, Receiver<(WindowId, Activity)>) {
        let (boot, boots) = mpsc::channel();
        let (events, activities) = mpsc::channel();
        (Self { boot, events }, boots, activities)
    }

    fn factory(
        self,
        gate: Option<Receiver<()>>,
        child: Option<AppWindow>,
    ) -> impl FnOnce(AppContext) -> Probe {
        move |context| {
            let state = LOCAL.with(Rc::clone);
            state.set(state.get() + 1);
            let _ = self.boot.send(Boot {
                context: context.clone(),
                thread: thread::current().id(),
                sequence: state.get(),
            });
            Probe {
                id: context.window_id(),
                context,
                events: self.events,
                gate,
                child,
                size: PhysicalSize {
                    width: 0,
                    height: 0,
                },
                _state: state,
            }
        }
    }
}

struct Probe {
    id: WindowId,
    context: AppContext,
    events: Sender<(WindowId, Activity)>,
    gate: Option<Receiver<()>>,
    child: Option<AppWindow>,
    size: PhysicalSize,
    _state: Rc<Cell<u32>>,
}

impl Application for Probe {
    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the multi-window test"
    )]
    fn event(
        &mut self,
        event: &WindowEvent,
        scheduler: &mut Scheduler,
        _: &WindowWaker,
    ) -> Result<(), Error> {
        match event {
            WindowEvent::PointerMoved { .. } => {
                let _ = self.events.send((self.id, Activity::Pointer));
                if let Some(gate) = self.gate.take() {
                    gate.recv_timeout(WAIT).unwrap();
                }
            }
            WindowEvent::Wake => {
                scheduler.request_at(DEADLINE);
                let _ = self.events.send((self.id, Activity::Wake));
            }
            WindowEvent::CloseRequested => {
                if let Some(child) = self.child.take() {
                    self.context.open_window(child).unwrap();
                }
            }
            WindowEvent::Destroyed => {
                let _ = self.events.send((self.id, Activity::Destroyed));
            }
            _ => {}
        }
        Ok(())
    }

    fn paint(&mut self, _: FrameTiming, size: PhysicalSize, _: f64) -> Result<PaintedScene, Error> {
        self.size = size;
        Ok(empty_scene())
    }

    fn frame_submitted(&mut self, submission: FrameSubmission) {
        let _ = self.events.send((
            self.id,
            Activity::Frame(
                submission.timing.kind,
                self.size,
                submission.timing.predicted_presentation_timestamp,
            ),
        ));
    }
}

struct Run {
    driver: Driver,
    windows: Vec<(WindowId, HeadlessOutput)>,
    worker: Option<JoinHandle<()>>,
    done: Receiver<Result<(), AppError>>,
}

impl Run {
    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the multi-window test"
    )]
    fn start(windows: Vec<AppWindow>) -> Self {
        let (ready, started) = mpsc::channel();
        let (done, result) = mpsc::channel();
        let worker = thread::spawn(move || {
            let (platform, driver) = HeadlessPlatform::new(INTERVAL).unwrap();
            let result = run_headless_multi_window(platform, windows, |_, outputs| {
                ready.send((driver, outputs.to_vec())).unwrap();
                Ok(())
            });
            done.send(result).unwrap();
        });
        let (driver, windows) = started.recv_timeout(WAIT).unwrap();
        Self {
            driver,
            windows,
            worker: Some(worker),
            done: result,
        }
    }

    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the multi-window test"
    )]
    fn point(&self, id: WindowId) {
        self.driver
            .pointer_moved(id, Point::new(1.0, 1.0), None)
            .unwrap();
    }

    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the multi-window test"
    )]
    fn close(&self, id: WindowId) {
        self.driver.request_user_close(id).unwrap();
    }

    #[expect(
        clippy::unwrap_used,
        reason = "a failed scripted operation invalidates the multi-window test"
    )]
    fn finish(mut self) -> Result<(), AppError> {
        let result = self.done.recv_timeout(WAIT).unwrap();
        self.worker.take().unwrap().join().unwrap();
        result
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        if self.worker.is_some() {
            for (id, _) in &self.windows {
                let _ = self.driver.request_user_close(*id);
            }
        }
    }
}

#[test]
fn dedicated_windows_handle_input_and_close_independently() {
    let (log, boots, events) = Log::new();
    let (release, gate) = mpsc::channel();
    let run = Run::start(vec![
        AppWindow::new(config(8.0), log.clone().factory(Some(gate), None)),
        AppWindow::new(config(10.0), log.factory(None, None)),
    ]);
    let a = run.windows[0].0;
    let b = run.windows[1].0;
    let first = boots.recv_timeout(WAIT).unwrap();
    let second = boots.recv_timeout(WAIT).unwrap();
    assert_ne!(first.thread, second.thread);
    assert_eq!((first.sequence, second.sequence), (1, 1));
    let initial = [
        events.recv_timeout(WAIT).unwrap(),
        events.recv_timeout(WAIT).unwrap(),
    ];
    assert!(initial.contains(&(
        a,
        Activity::Frame(
            FrameKind::Resize,
            PhysicalSize {
                width: 8,
                height: 6
            },
            INTERVAL
        )
    )));
    assert!(initial.contains(&(
        b,
        Activity::Frame(
            FrameKind::Resize,
            PhysicalSize {
                width: 10,
                height: 6
            },
            INTERVAL
        )
    )));

    run.point(a);
    assert_eq!(events.recv_timeout(WAIT).unwrap(), (a, Activity::Pointer));
    run.point(b);
    assert_eq!(events.recv_timeout(WAIT).unwrap(), (b, Activity::Pointer));
    run.close(b);
    assert_eq!(events.recv_timeout(WAIT).unwrap(), (b, Activity::Destroyed));
    release.send(()).unwrap();
    run.close(a);
    assert_eq!(events.recv_timeout(WAIT).unwrap(), (a, Activity::Destroyed));
    run.finish().unwrap();
}

#[test]
fn display_sync_request_runs_on_the_headless_multi_window_runner() {
    let (log, boots, events) = Log::new();
    let run = Run::start(vec![
        AppWindow::new(config(8.0), log.factory(None, None)).with_display_sync(),
    ]);
    let boot = boots.recv_timeout(WAIT).unwrap();
    assert_eq!(boot.context.window_id(), run.windows[0].0);
    assert!(matches!(
        events.recv_timeout(WAIT).unwrap(),
        (
            _,
            Activity::Frame(
                FrameKind::Resize,
                PhysicalSize {
                    width: 8,
                    height: 6
                },
                INTERVAL
            )
        )
    ));
    run.close(boot.context.window_id());
    run.finish().unwrap();
}

#[test]
fn shared_windows_interleave_backlogged_events_and_reach_a_virtual_deadline() {
    let (log, boots, events) = Log::new();
    let (release, gate) = mpsc::channel();
    let run = Run::start(vec![
        AppWindow::shared(config(8.0), log.clone().factory(Some(gate), None)),
        AppWindow::shared(config(10.0), log.factory(None, None)),
    ]);
    let first = boots.recv_timeout(WAIT).unwrap();
    let second = boots.recv_timeout(WAIT).unwrap();
    assert_eq!(first.thread, second.thread);
    assert_eq!((first.sequence, second.sequence), (1, 2));
    let (a, b) = (first.context.window_id(), second.context.window_id());
    for _ in 0..2 {
        assert!(matches!(
            events.recv_timeout(WAIT).unwrap().1,
            Activity::Frame(FrameKind::Resize, _, _)
        ));
    }
    run.point(a);
    assert_eq!(events.recv_timeout(WAIT).unwrap(), (a, Activity::Pointer));
    for _ in 0..8 {
        run.point(a);
    }
    run.point(b);
    release.send(()).unwrap();
    let delivered: Vec<_> = (0..9).map(|_| events.recv_timeout(WAIT).unwrap()).collect();
    assert!(delivered[..2].contains(&(b, Activity::Pointer)));

    second.context.waker().wake().unwrap();
    assert_eq!(events.recv_timeout(WAIT).unwrap(), (b, Activity::Wake));
    run.driver.advance_to(DEADLINE - INTERVAL).unwrap();
    assert_eq!(run.driver.counters(b).unwrap().frames, 0);
    run.driver.advance_to(DEADLINE).unwrap();
    let cutoff = Instant::now() + WAIT;
    let submitted = loop {
        run.driver.advance_by(INTERVAL).unwrap();
        if let Ok(submitted) = events.recv_timeout(Duration::from_millis(2)) {
            break submitted;
        }
        assert!(
            Instant::now() < cutoff,
            "shared worker missed a virtual deadline"
        );
    };
    assert!(
        matches!(submitted, (id, Activity::Frame(FrameKind::Vsync, _, time)) if id == b && time > DEADLINE)
    );
    assert_eq!(run.driver.counters(a).unwrap().frames, 0);
    run.close(a);
    run.close(b);
    run.finish().unwrap();
    assert!(first.context.waker().wake().is_err());
    assert!(second.context.waker().wake().is_err());
}

#[test]
fn closing_the_last_window_can_open_a_new_shared_window() {
    let (log, boots, events) = Log::new();
    let child = AppWindow::shared(config(10.0), log.clone().factory(None, None));
    let mut run = Run::start(vec![AppWindow::shared(
        config(8.0),
        log.factory(None, Some(child)),
    )]);
    let parent = boots.recv_timeout(WAIT).unwrap();
    let parent_id = parent.context.window_id();
    assert!(matches!(
        events.recv_timeout(WAIT).unwrap().1,
        Activity::Frame(FrameKind::Resize, _, _)
    ));
    run.close(parent_id);

    let child = boots.recv_timeout(WAIT).unwrap();
    let child_id = child.context.window_id();
    let output = child.context.headless_output().unwrap();
    run.windows.push((child_id, output.clone()));
    assert_ne!(parent_id, child_id);
    assert_eq!(parent.thread, child.thread);
    assert_eq!(child.sequence, 2);
    let events = [
        events.recv_timeout(WAIT).unwrap(),
        events.recv_timeout(WAIT).unwrap(),
    ];
    assert!(events.contains(&(parent_id, Activity::Destroyed)));
    assert!(events.contains(&(
        child_id,
        Activity::Frame(
            FrameKind::Resize,
            PhysicalSize {
                width: 10,
                height: 6
            },
            INTERVAL
        )
    )));
    assert_eq!(output.snapshot().unwrap().presents, 1);
    run.close(child_id);
    run.finish().unwrap();
}

#[test]
fn a_shared_window_factory_error_releases_its_endpoint_and_leaves_its_peer_running() {
    let (log, boots, events) = Log::new();
    let run = Run::start(vec![
        AppWindow::try_shared(config(8.0), |_| {
            Err::<Probe, _>(Error::Application("factory failed".into()))
        }),
        AppWindow::shared(config(10.0), log.factory(None, None)),
    ]);
    let live = boots.recv_timeout(WAIT).unwrap().context.window_id();
    assert_eq!(live, run.windows[1].0);
    assert!(matches!(
        events.recv_timeout(WAIT).unwrap().1,
        Activity::Frame(FrameKind::Resize, _, _)
    ));
    run.point(live);
    assert_eq!(
        events.recv_timeout(WAIT).unwrap(),
        (live, Activity::Pointer)
    );
    run.close(live);
    assert!(matches!(
        run.finish(),
        Err(AppError::Core(Error::Application(message))) if message == "factory failed"
    ));
}

struct LocalApplication<F>(F);

impl<F: FnMut(&WindowEvent)> Application for LocalApplication<F> {
    fn event(
        &mut self,
        event: &WindowEvent,
        _: &mut Scheduler,
        _: &WindowWaker,
    ) -> Result<(), Error> {
        (self.0)(event);
        Ok(())
    }

    fn paint(&mut self, _: FrameTiming, _: PhysicalSize, _: f64) -> Result<PaintedScene, Error> {
        Ok(empty_scene())
    }
}

struct LocalState {
    value: Cell<u32>,
    dropped: Sender<ThreadId>,
}

impl Drop for LocalState {
    fn drop(&mut self) {
        let _ = self.dropped.send(thread::current().id());
    }
}

#[expect(
    clippy::expect_used,
    reason = "an unresolved window request fails the test after the observation timeout"
)]
fn open_result(open: &WindowOpen) -> Result<WindowId, WindowOpenError> {
    open.wait_timeout(WAIT)
        .expect("window open did not resolve")
}

#[test]
fn shared_peer_can_capture_rc_and_outlive_its_parent_without_synthetic_wakes() {
    let (created, contexts) = mpsc::channel();
    let (opened, opens) = mpsc::channel();
    let (observed, child_events) = mpsc::channel();
    let (dropped, drops) = mpsc::channel();
    let mut run = Run::start(vec![AppWindow::shared(config(8.0), move |context| {
        created
            .send((context.clone(), thread::current().id()))
            .unwrap();
        let state = Rc::new(LocalState {
            value: Cell::new(1),
            dropped,
        });
        let mut child = Some((created, observed));
        LocalApplication(move |event: &WindowEvent| match event {
            WindowEvent::PointerMoved { .. } => {
                let Some((created, observed)) = child.take() else {
                    return;
                };
                let peer_state = Rc::clone(&state);
                let open = context
                    .open_shared_window(config(10.0), move |peer| {
                        assert_eq!(peer_state.value.get(), 2);
                        created.send((peer, thread::current().id())).unwrap();
                        LocalApplication(move |event: &WindowEvent| match event {
                            WindowEvent::PointerMoved { .. } => {
                                observed.send(peer_state.value.get()).unwrap();
                            }
                            WindowEvent::Wake => panic!("synthetic wake in shared peer"),
                            _ => {}
                        })
                    })
                    .unwrap();
                assert_eq!(open.try_result(), None);
                state.value.set(2);
                opened.send(open).unwrap();
            }
            WindowEvent::Destroyed => state.value.set(3),
            WindowEvent::Wake => panic!("synthetic wake in shared parent"),
            _ => {}
        })
    })]);
    let (parent, owner) = contexts.recv_timeout(WAIT).unwrap();
    let capabilities = parent.capabilities();
    assert!(!capabilities.native_surface);
    assert_eq!(
        capabilities.frame_policies,
        [
            FramePolicyKind::OnDemand,
            FramePolicyKind::ContinuousWindow,
            FramePolicyKind::ContinuousLayer
        ]
    );
    assert_eq!(capabilities.desktop, DesktopCapabilities::all());
    assert!(
        parent
            .open_shared_window(config(10.0), |_| LocalApplication(|_: &WindowEvent| {}))
            .is_err()
    );

    let parent_id = parent.window_id();
    run.point(parent_id);
    let open = opens.recv_timeout(WAIT).unwrap();
    let (child, worker) = contexts.recv_timeout(WAIT).unwrap();
    let child_id = child.window_id();
    run.windows
        .push((child_id, child.headless_output().unwrap()));
    assert_eq!(open_result(&open), Ok(child_id));
    assert_eq!(owner, worker);
    assert_eq!(child.capabilities(), capabilities);
    run.driver.advance_by(INTERVAL).unwrap();
    run.point(child_id);
    assert_eq!(child_events.recv_timeout(WAIT).unwrap(), 2);
    assert_eq!(run.driver.counters(parent_id).unwrap().frames, 0);
    assert_eq!(run.driver.counters(child_id).unwrap().frames, 0);

    run.close(parent_id);
    // Close intent is followed by destruction on the shared worker. The peer
    // may get one turn before destruction is processed.
    let cutoff = Instant::now() + WAIT;
    loop {
        run.point(child_id);
        if child_events.recv_timeout(WAIT).unwrap() == 3 {
            break;
        }
        assert!(
            Instant::now() < cutoff,
            "parent did not process destruction"
        );
    }
    assert!(matches!(drops.try_recv(), Err(mpsc::TryRecvError::Empty)));
    run.close(child_id);
    run.finish().unwrap();
    assert_eq!(drops.recv_timeout(WAIT).unwrap(), owner);
}

#[test]
fn a_dynamic_dedicated_factory_failure_resolves_before_its_peer_closes() {
    let (log, boots, events) = Log::new();
    let run = Run::start(vec![AppWindow::new(config(8.0), log.factory(None, None))]);
    let parent = boots.recv_timeout(WAIT).unwrap();
    let id = parent.context.window_id();
    assert!(matches!(
        events.recv_timeout(WAIT).unwrap().1,
        Activity::Frame(FrameKind::Resize, _, _)
    ));
    let (started, starts) = mpsc::channel();
    let open = parent
        .context
        .open_window_tracked(AppWindow::try_new(config(10.0), move |_| {
            started.send(thread::current().id()).unwrap();
            Err::<Probe, _>(Error::Application("dedicated factory failed".into()))
        }))
        .unwrap();
    assert_ne!(starts.recv_timeout(WAIT).unwrap(), parent.thread);
    assert!(
        matches!(open_result(&open), Err(WindowOpenError::Failed(message)) if message.contains("dedicated factory failed"))
    );
    run.point(id);
    assert_eq!(events.recv_timeout(WAIT).unwrap(), (id, Activity::Pointer));
    run.close(id);
    assert!(
        matches!(run.finish(), Err(AppError::Core(Error::Application(message))) if message == "dedicated factory failed")
    );
}

#[test]
fn an_invalid_dynamic_window_resolves_without_invoking_its_factory() {
    let (log, boots, _) = Log::new();
    let run = Run::start(vec![AppWindow::new(config(8.0), log.factory(None, None))]);
    let parent = boots.recv_timeout(WAIT).unwrap();
    let (invoked, invocations) = mpsc::channel();
    let open = parent
        .context
        .open_window_tracked(AppWindow::new(config(-1.0), move |_| {
            invoked.send(()).unwrap();
            LocalApplication(|_: &WindowEvent| {})
        }))
        .unwrap();
    assert!(
        matches!(open_result(&open), Err(WindowOpenError::Failed(message)) if message.contains("invalid window attributes"))
    );
    assert_eq!(
        invocations.try_recv(),
        Err(mpsc::TryRecvError::Disconnected)
    );
    run.close(parent.context.window_id());
    assert!(matches!(
        run.finish(),
        Err(AppError::Platform(
            oxiview_platform::Error::InvalidWindowAttributes(_)
        ))
    ));
}

#[expect(
    clippy::unwrap_used,
    reason = "a failed scripted operation invalidates the multi-window test"
)]
fn assert_exit_cancels_open(admit_endpoint: bool) {
    let (release, gate) = mpsc::channel();
    let (resume, blocked) = mpsc::channel();
    let (opened, opens) = mpsc::channel();
    let (dropped, drops) = mpsc::channel();
    let (invoked, invocations) = mpsc::channel();
    let (finished, results) = mpsc::channel();
    let runner = thread::spawn(move || {
        let (platform, _) = HeadlessPlatform::new(INTERVAL).unwrap();
        let mut receipt = None;
        let result = run_headless_multi_window(
            platform,
            vec![AppWindow::shared(config(8.0), move |context| {
                gate.recv_timeout(WAIT).unwrap();
                let state = Rc::new(LocalState {
                    value: Cell::new(1),
                    dropped,
                });
                let open = context
                    .open_shared_window(config(10.0), move |_| {
                        invoked.send(state.value.get()).unwrap();
                        LocalApplication(|_: &WindowEvent| {})
                    })
                    .unwrap();
                opened.send((open, thread::current().id())).unwrap();
                blocked.recv_timeout(WAIT).unwrap();
                LocalApplication(|_: &WindowEvent| {})
            })],
            |main, _| {
                let dispatcher = main.dispatcher()?;
                let quit = move |main: &mut dyn oxiview_platform::EventLoopContext| {
                    main.request_exit().unwrap();
                    resume.send(()).unwrap();
                };
                // Both operations enter the same dispatch batch. Changing their
                // order lets exit discard either the dispatch or the handed-off job.
                let mut quit = Some(quit);
                if !admit_endpoint {
                    dispatcher.dispatch(quit.take().unwrap())?;
                }
                release.send(()).unwrap();
                let open = opens.recv_timeout(WAIT).unwrap();
                assert_eq!(open.0.try_result(), None);
                receipt = Some(open);
                if let Some(quit) = quit {
                    dispatcher.dispatch(quit)?;
                }
                Ok(())
            },
        );
        finished.send((result, receipt.unwrap())).unwrap();
    });
    let (result, (open, owner)) = results.recv_timeout(WAIT).unwrap();
    runner.join().unwrap();
    assert_eq!(open.try_result(), Some(Err(WindowOpenError::Cancelled)));
    assert_eq!(
        invocations.try_recv(),
        Err(mpsc::TryRecvError::Disconnected)
    );
    assert_eq!(drops.recv_timeout(WAIT).unwrap(), owner);
    assert!(matches!(result, Err(AppError::Operation(message)) if message.contains("cancelled")));
}

#[test]
fn exit_discards_batched_opens_and_drops_the_local_factory_on_its_worker() {
    assert_exit_cancels_open(false);
}

#[test]
fn exit_before_worker_initialization_cancels_an_open_with_an_endpoint() {
    assert_exit_cancels_open(true);
}

#[test]
fn headless_underlay_publication_repaints_without_republishing_geometry()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_base::{PixelSize, Rect, RgbaImage};
    use oxiview_style::{Length, Style};
    let (mounted, source) = mpsc::channel();
    let run = Run::start(vec![AppWindow::view(config(8.0), move |context, _| {
        let content = context.underlay_content();
        let _ = mounted.send(content.clone());
        let mut style = Style::default();
        style.layout.width = Length::Percent(1.0);
        style.layout.height = Length::Percent(1.0);
        oxiview_core::node().style(style).underlay(content)
    })]);
    let (id, output) = &run.windows[0];
    let id = *id;
    let content = source.recv_timeout(WAIT)?;
    let initial = output
        .wait_frame_timeout(0, WAIT)?
        .ok_or("missing first presentation")?;
    assert_eq!(
        &initial
            .image
            .as_ref()
            .ok_or("missing placeholder")?
            .pixels()[..4],
        &[156, 156, 156, 255]
    );
    assert_eq!(
        content.physical_size(),
        PixelSize {
            width: 8,
            height: 6
        }
    );
    assert_eq!(
        run.driver.underlay_rect(id)?,
        Some(Rect::new(0.0, 0.0, 8.0, 6.0))
    );
    assert_eq!(run.driver.counters(id)?.underlay_rect_updates, 1);
    content.publish_fallback(Some(RgbaImage::new(
        PixelSize {
            width: 1,
            height: 1,
        },
        vec![12, 34, 56, 255],
    )?));
    let limit = Instant::now() + WAIT;
    let next = loop {
        run.driver.advance_by(INTERVAL)?;
        if let Some(output) =
            output.wait_frame_timeout(initial.presents, Duration::from_millis(5))?
        {
            break output;
        }
        assert!(
            Instant::now() < limit,
            "published fallback did not wake the window"
        );
    };
    assert_eq!(
        &next.image.ok_or("missing CPU frame")?.pixels()[..4],
        &[12, 34, 56, 255]
    );
    assert_eq!(run.driver.counters(id)?.underlay_rect_updates, 1);
    let size = PhysicalSize {
        width: 24,
        height: 10,
    };
    let token = run.driver.resize(id, size, 2.0)?;
    run.driver.wait_resize(id, token)?;
    assert_eq!(
        run.driver.underlay_rect(id)?,
        Some(Rect::new(0.0, 0.0, 12.0, 5.0))
    );
    assert_eq!(run.driver.counters(id)?.underlay_rect_updates, 2);
    assert_eq!(
        content.physical_size(),
        PixelSize {
            width: 24,
            height: 10
        }
    );
    let suspended = run.driver.resize(
        id,
        PhysicalSize {
            width: 0,
            height: 0,
        },
        2.0,
    )?;
    run.driver.wait_resize(id, suspended)?;
    assert!(run.driver.underlay_rect(id)?.is_none());
    assert_eq!(
        content.physical_size(),
        PixelSize {
            width: 0,
            height: 0
        }
    );
    run.close(id);
    run.finish()?;
    Ok(())
}

#[path = "multi_window/native_views.rs"]
mod native_views;
