//! Public headless coverage for run-scoped interaction-state transitions.

use oxiview_app::{
    AppRunOptions, AppWindow, run_headless, run_headless_multi_window_with_options,
    run_headless_with_options,
};
use oxiview_base::{Point, Size};
use oxiview_core::UiTree;
use oxiview_platform::{
    EventLoopContext, EventLoopDispatcher, PhysicalSize, WindowAttributes, WindowEvent, WindowId,
    WindowWaker,
};
use oxiview_platform_headless::{Driver, HeadlessPlatform};
use oxiview_scene::{NodeKind, Scene};
use oxiview_window::{Application, Error, FrameTiming, PaintedScene, Scheduler};
use std::{
    rc::Rc,
    sync::mpsc::{self, Receiver, SyncSender},
    thread::{self, ThreadId},
    time::Duration,
};

const INTERVAL: Duration = Duration::from_millis(10);
const WAIT: Duration = Duration::from_secs(5);
const OPT_OUT: AppRunOptions = AppRunOptions::new().with_state_transitions(false);

fn attributes() -> WindowAttributes {
    WindowAttributes {
        title: "Run options".into(),
        logical_size: Size::new(8.0, 6.0),
        resize_timeout: Duration::from_millis(100),
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "invalid run observations or setup fail the window options fixture"
)]
fn receive<T>(receiver: &Receiver<T>) -> T {
    receiver.recv_timeout(WAIT).unwrap()
}

struct ExitOnDrop(EventLoopDispatcher);

impl Drop for ExitOnDrop {
    fn drop(&mut self) {
        let _ = self.0.dispatch(|main| {
            let _ = main.request_exit();
        });
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Observation {
    Factory(Option<WindowId>, ThreadId, bool),
    Paint(bool),
    Pointer(bool),
}

struct Probe {
    observations: SyncSender<Observation>,
    on_pointer: Option<Box<dyn FnOnce()>>,
}

impl Probe {
    #[expect(
        clippy::unwrap_used,
        reason = "invalid run observations or setup fail the window options fixture"
    )]
    fn new(id: Option<WindowId>, observations: SyncSender<Observation>) -> Self {
        let tree = UiTree::new().unwrap();
        observations
            .send(Observation::Factory(
                id,
                thread::current().id(),
                tree.state_transitions_enabled(),
            ))
            .unwrap();
        Self {
            observations,
            on_pointer: None,
        }
    }
}

impl Application for Probe {
    #[expect(
        clippy::unwrap_used,
        reason = "invalid run observations or setup fail the window options fixture"
    )]
    fn event(
        &mut self,
        event: &WindowEvent,
        _: &mut Scheduler,
        _: &WindowWaker,
    ) -> Result<(), Error> {
        if matches!(event, WindowEvent::PointerMoved { .. }) {
            let tree = UiTree::new()?;
            self.observations
                .send(Observation::Pointer(tree.state_transitions_enabled()))
                .unwrap();
            if let Some(callback) = self.on_pointer.take() {
                callback();
            }
        }
        Ok(())
    }

    #[expect(
        clippy::unwrap_used,
        reason = "invalid run observations or setup fail the window options fixture"
    )]
    fn paint(&mut self, _: FrameTiming, _: PhysicalSize, _: f64) -> Result<PaintedScene, Error> {
        let tree = UiTree::new()?;
        self.observations
            .send(Observation::Paint(tree.state_transitions_enabled()))
            .unwrap();
        let mut scene = Scene::new();
        let root = scene.insert(None, 0, NodeKind::Opacity(1.0)).unwrap();
        Ok(PaintedScene {
            scene,
            root,
            native_views: Default::default(),
            underlay: None,
        })
    }
}

#[expect(
    clippy::panic,
    reason = "invalid run observations or setup fail the window options fixture"
)]
fn initialized(
    observations: &Receiver<Observation>,
    expected: bool,
) -> (Option<WindowId>, ThreadId) {
    let Observation::Factory(id, thread, enabled) = receive(observations) else {
        panic!("expected factory observation");
    };
    assert_eq!(enabled, expected);
    assert_eq!(receive(observations), Observation::Paint(expected));
    (id, thread)
}

#[expect(
    clippy::unwrap_used,
    reason = "invalid run observations or setup fail the window options fixture"
)]
fn point(driver: &Driver, id: WindowId, observations: &Receiver<Observation>, expected: bool) {
    driver
        .pointer_moved(id, Point::new(1.0, 1.0), None)
        .unwrap();
    assert_eq!(receive(observations), Observation::Pointer(expected));
}

#[expect(
    clippy::unwrap_used,
    reason = "invalid run observations or setup fail the window options fixture"
)]
fn check_single_window(options: Option<AppRunOptions>, expected: bool) {
    let (ready, started) = mpsc::sync_channel(1);
    let (observed, observations) = mpsc::sync_channel(3);
    let (done, finished) = mpsc::sync_channel(1);
    let runner = thread::spawn(move || {
        let (platform, driver) = HeadlessPlatform::new(INTERVAL).unwrap();
        let factory = || Ok(Probe::new(None, observed));
        let publish = |main: &mut dyn EventLoopContext, id, output| {
            let exit = ExitOnDrop(main.dispatcher()?);
            ready.send((driver, id, output, exit)).unwrap();
            Ok(())
        };
        let result = match options {
            Some(options) => {
                run_headless_with_options(platform, options, attributes(), factory, publish)
            }
            None => run_headless(platform, attributes(), factory, publish),
        };
        done.send(result).unwrap();
    });
    let (driver, id, output, _exit) = receive(&started);
    initialized(&observations, expected);
    point(&driver, id, &observations, expected);
    assert_eq!(output.snapshot().unwrap().presents, 1);
    driver.request_user_close(id).unwrap();
    receive(&finished).unwrap();
    runner.join().unwrap();
}

#[test]
fn configured_single_window_disables_transitions_in_factory_and_callbacks() {
    check_single_window(Some(OPT_OUT), false);
}

#[test]
fn dynamic_peers_inherit_run_options_while_an_independent_run_uses_defaults() {
    let (ready, started) = mpsc::sync_channel(1);
    let (done, finished) = mpsc::sync_channel(1);
    let (resume, paused) = mpsc::sync_channel(1);
    let (root_observed, root_observations) = mpsc::sync_channel(3);
    let (dedicated_observed, dedicated_observations) = mpsc::sync_channel(3);
    let (shared_observed, shared_observations) = mpsc::sync_channel(3);
    let runner = thread::spawn(move || {
        let (platform, driver) = HeadlessPlatform::new(INTERVAL).unwrap();
        let root = AppWindow::shared(attributes(), move |context| {
            let mut probe = Probe::new(Some(context.window_id()), root_observed);
            let owner = Rc::new(thread::current().id());
            probe.on_pointer = Some(Box::new(move || {
                receive(&paused);
                context
                    .open_window(AppWindow::new(attributes(), move |peer| {
                        Probe::new(Some(peer.window_id()), dedicated_observed)
                    }))
                    .unwrap();
                context
                    .open_shared_window(attributes(), move |peer| {
                        assert_eq!(*owner, thread::current().id());
                        Probe::new(Some(peer.window_id()), shared_observed)
                    })
                    .unwrap();
            }));
            probe
        });
        let result =
            run_headless_multi_window_with_options(platform, OPT_OUT, vec![root], |main, _| {
                let exit = ExitOnDrop(main.dispatcher()?);
                ready.send((driver, exit)).unwrap();
                Ok(())
            });
        done.send(result).unwrap();
    });

    let (driver, _exit) = receive(&started);
    let (root, root_thread) = initialized(&root_observations, false);
    let root = root.unwrap();
    point(&driver, root, &root_observations, false);

    // The root remains inside its pointer callback until the independent run exits.
    assert!(UiTree::new().unwrap().state_transitions_enabled());
    check_single_window(None, true);
    resume.send(()).unwrap();

    let (dedicated, dedicated_thread) = initialized(&dedicated_observations, false);
    let (shared, shared_thread) = initialized(&shared_observations, false);
    assert_ne!(dedicated_thread, root_thread);
    assert_eq!(shared_thread, root_thread);
    let dedicated = dedicated.unwrap();
    let shared = shared.unwrap();
    point(&driver, dedicated, &dedicated_observations, false);
    point(&driver, shared, &shared_observations, false);

    for id in [dedicated, shared, root] {
        driver.request_user_close(id).unwrap();
    }
    receive(&finished).unwrap();
    runner.join().unwrap();
}
