//! Bounded macOS smoke check for external content, developer tools and idle page exits.

use crate::{
    Result,
    app::{Host, SIZE, failure},
    catalog::{DevTool, Page, Showcase},
    compositing::LiveSnapshot,
    i18n::Locale,
};
use oxiview::{
    AppContext, AppWindow, FramePolicy, ManagedWindow, UiTree, WindowAttributes, WindowHost,
    desktop::{PhysicalSize, PlatformCommand, SystemPreferences, WindowEvent, WindowWaker},
    window::{Application, Error, FrameSubmission, FrameTiming, PaintedScene, Scheduler},
};
use oxiview_app::run_macos_multi_window;
use oxiview_platform_macos::{MacOsControl, MacOsPlatform};
use std::{
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
struct Observation {
    page: Page,
    policy: FramePolicy,
    scheduler_policy: FramePolicy,
    needs_frame: bool,
    has_deadline: bool,
    submissions: u64,
    underlay_mounted: bool,
    native_views: usize,
    live: LiveSnapshot,
}

enum Command {
    Inspect,
    Go(Page, Locale),
    PlayVideo,
}

struct Request {
    command: Command,
    reply: Sender<Observation>,
}

struct Port {
    context: AppContext,
    requests: Sender<Request>,
}

impl Port {
    fn send(&self, command: Command) -> Result<Observation> {
        let (reply, rx) = mpsc::channel();
        self.requests
            .send(Request { command, reply })
            .map_err(|_| "oxiview-ui-design window closed")?;
        self.context.waker().wake()?;
        Ok(rx.recv_timeout(Duration::from_secs(8))?)
    }
}

struct Observed {
    managed: ManagedWindow<Host>,
    requests: Receiver<Request>,
    submissions: u64,
    underlay_mounted: bool,
    native_views: usize,
    scheduler_policy: FramePolicy,
}

impl Observed {
    fn snapshot(&self) -> Result<Observation> {
        let host = self.managed.host();
        let tree = self.managed.tree();
        Ok(Observation {
            page: host.studio.page.get()?,
            policy: tree.frame_policy(),
            scheduler_policy: self.scheduler_policy,
            needs_frame: tree.frame_demand().needs_frame(),
            has_deadline: host.next_deadline().is_some(),
            submissions: self.submissions,
            underlay_mounted: self.underlay_mounted,
            native_views: self.native_views,
            live: host.studio.external.borrow().live_snapshot(),
        })
    }
}

impl Application for Observed {
    fn initialize_preferences(&mut self, p: SystemPreferences) -> std::result::Result<(), Error> {
        self.managed.initialize_preferences(p)
    }

    fn event(
        &mut self,
        event: &WindowEvent,
        scheduler: &mut Scheduler,
        waker: &WindowWaker,
    ) -> std::result::Result<(), Error> {
        self.managed.event(event, scheduler, waker)?;
        self.scheduler_policy = scheduler.frame_policy();
        if matches!(event, WindowEvent::Wake) {
            for req in self.requests.try_iter() {
                match req.command {
                    Command::Inspect => {}
                    Command::Go(page, locale) => {
                        self.managed
                            .host()
                            .studio
                            .locale
                            .set_if_changed(locale)
                            .map_err(failure)?;
                        self.managed.host().studio.go(page);
                        self.managed.event(&WindowEvent::Wake, scheduler, waker)?;
                    }
                    Command::PlayVideo => {
                        self.managed.host().studio.external.borrow().toggle_play();
                        self.managed.event(&WindowEvent::Wake, scheduler, waker)?;
                    }
                }
                self.scheduler_policy = scheduler.frame_policy();
                let obs = self.snapshot().map_err(failure)?;
                let _ = req.reply.send(obs);
            }
        }
        Ok(())
    }

    fn paint(
        &mut self,
        timing: FrameTiming,
        size: PhysicalSize,
        scale: f64,
    ) -> std::result::Result<PaintedScene, Error> {
        let scene = self.managed.paint(timing, size, scale)?;
        self.underlay_mounted = scene.underlay.is_some();
        self.native_views = scene.native_views.placements.len();
        Ok(scene)
    }

    fn flush_platform(
        &mut self,
        commands: &mut Vec<PlatformCommand>,
    ) -> std::result::Result<(), Error> {
        self.managed.flush_platform(commands)
    }

    fn frame_submitted(&mut self, submission: FrameSubmission) {
        self.submissions += 1;
        self.managed.frame_submitted(submission);
    }
}

/// Exercises 3D & External and Developer Tools on macOS and verifies zero-frame page exits.
///
/// # Errors
/// Returns the first native presentation, media playback, or idle-settlement failure.
pub(crate) fn smoke() -> Result<()> {
    let (done, watch) = mpsc::channel::<()>();
    let watchdog = thread::Builder::new()
        .name("ui-design-smoke-watchdog".into())
        .spawn(move || {
            if watch.recv_timeout(Duration::from_secs(16)) == Err(mpsc::RecvTimeoutError::Timeout) {
                #[expect(
                    clippy::print_stderr,
                    reason = "report native smoke watchdog timeout before exit"
                )]
                {
                    eprintln!("oxiview-ui-design native smoke exceeded 16 seconds");
                }
                std::process::exit(1);
            }
        })?;
    let backend = MacOsPlatform::default()
        .with_metal_drawables()
        .with_presentation_diagnostics();
    let control = backend.control();
    let (ready, port_rx) = mpsc::channel();
    let window = AppWindow::try_new(
        WindowAttributes {
            title: "Linear Precision — oxiview UI Design".into(),
            logical_size: SIZE,
            resize_timeout: Duration::from_millis(250),
        },
        move |context| {
            let mut tree = UiTree::new().map_err(failure)?;
            let host = Host::mount(Some(context.clone()), &mut tree, false)?;
            let (requests, rx) = mpsc::channel();
            ready.send(Port { context, requests }).map_err(failure)?;
            Ok(Observed {
                managed: ManagedWindow::new(tree, SIZE, host),
                requests: rx,
                submissions: 0,
                underlay_mounted: false,
                native_views: 0,
                scheduler_policy: FramePolicy::OnDemand,
            })
        },
    )
    .with_display_sync();
    let worker = thread::Builder::new()
        .name("ui-design-native-smoke".into())
        .spawn(move || {
            let result = port_rx
                .recv_timeout(Duration::from_secs(3))
                .map_err(Into::into)
                .and_then(|port| {
                    Driver {
                        port,
                        control: &control,
                        deadline: Instant::now() + Duration::from_secs(13),
                        presented: 0,
                    }
                    .run()
                });
            let exit = control.request_exit();
            result?;
            exit?;
            Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
        })?;
    let app = run_macos_multi_window(backend, vec![window]);
    let result = worker.join().map_err(|_| "ui-design smoke panicked")?;
    drop(done);
    watchdog.join().map_err(|_| "watchdog panicked")?;
    app?;
    result
}

struct Driver<'a> {
    port: Port,
    control: &'a MacOsControl,
    deadline: Instant,
    presented: u64,
}

impl Driver<'_> {
    fn drain_callbacks(&mut self) -> Result<u64> {
        for (_, t) in self
            .control
            .diagnostic_presented_drawables_for_window(self.port.context.window_id())?
        {
            if t.is_finite() && t > 0. {
                self.presented += 1;
            }
        }
        Ok(self.presented)
    }

    fn until(
        &mut self,
        label: &str,
        mut predicate: impl FnMut(&Observation, u64) -> Result<bool>,
    ) -> Result<Observation> {
        while Instant::now() < self.deadline {
            let obs = self.port.send(Command::Inspect)?;
            let presented = self.drain_callbacks()?;
            if predicate(&obs, presented)? {
                return Ok(obs);
            }
            thread::sleep(Duration::from_millis(12));
        }
        Err(format!("Timed out waiting for {label}").into())
    }

    fn check_exit_idle(&mut self, destination: Page, locale: Locale) -> Result<()> {
        self.port.send(Command::Go(destination, locale))?;
        self.until("settled page exit", |o, _| {
            Ok(o.page == destination
                && o.policy == FramePolicy::OnDemand
                && o.scheduler_policy == FramePolicy::OnDemand
                && !o.needs_frame
                && !o.has_deadline
                && !o.underlay_mounted
                && o.native_views == 0)
        })?;
        thread::sleep(Duration::from_millis(120));
        let before = self.port.send(Command::Inspect)?;
        let events = self.control.frame_events()?;
        thread::sleep(Duration::from_millis(350));
        let after = self.port.send(Command::Inspect)?;
        if after.submissions != before.submissions || self.control.frame_events()? != events {
            return Err("Page exit did not settle to zero frame requests".into());
        }
        Ok(())
    }

    fn run(&mut self) -> Result<()> {
        self.until("initial showcase submission", |o, _| Ok(o.submissions > 0))?;

        // 1. Windowed 3D Viewport (EN): live continuous layer + Metal presentations.
        let before_vp = self.drain_callbacks()?;
        let start = self.port.send(Command::Go(
            Page::Compositing(Showcase::Viewport),
            Locale::En,
        ))?;
        self.until("live 3D viewport rotation", |o, presented| {
            Ok(o.policy.continuous_layer().is_some()
                && o.submissions > start.submissions + 2
                && o.live.camera_yaw != start.live.camera_yaw
                && presented > before_vp)
        })?;
        self.check_exit_idle(Page::Design(0), Locale::En)?;

        // 2. Continuous Frame Policies (EN): live continuous turns, then clean exit.
        let before_pol = self.drain_callbacks()?;
        let pol = self.port.send(Command::Go(
            Page::Compositing(Showcase::Policies),
            Locale::En,
        ))?;
        self.until("live continuous policy turns", |o, presented| {
            Ok(o.policy.is_continuous()
                && o.submissions > pol.submissions + 2
                && presented > before_pol)
        })?;
        self.check_exit_idle(Page::Overview, Locale::En)?;

        // 3. Full-Window Game Mode & HUD (中文): independent underlay + quiet OnDemand UI.
        self.port
            .send(Command::Go(Page::Compositing(Showcase::Game), Locale::Zh))?;
        self.until("live underlay presentations", |o, _| {
            Ok(o.underlay_mounted
                && o.policy == FramePolicy::OnDemand
                && o.live.underlay_presentations >= 4)
        })?;
        self.check_exit_idle(Page::Design(0), Locale::Zh)?;

        // 4. Native Video Panel (中文): live AVPlayerView HEVC playback, then exit while playing.
        self.port
            .send(Command::Go(Page::Compositing(Showcase::Video), Locale::Zh))?;
        self.until("mounted native AVPlayerView", |o, _| {
            Ok(o.native_views == 1 && o.live.native_video)
        })?;
        self.port.send(Command::PlayVideo)?;
        self.until("live HEVC video playback", |o, _| {
            Ok(o.live.video_playing && o.live.video_position > Duration::from_millis(80))
        })?;
        self.check_exit_idle(Page::Overview, Locale::En)?;

        for tool in DevTool::ALL {
            let page = Page::DevTools(tool);
            let before = self.drain_callbacks()?;
            let start = self.port.send(Command::Go(page, Locale::En))?;
            self.until(tool.title(Locale::En), |o, presented| {
                Ok(o.page == page && o.submissions > start.submissions && presented > before)
            })?;
            self.check_exit_idle(Page::Overview, Locale::En)?;
        }

        #[expect(clippy::print_stdout, reason = "report native showcase smoke outcomes")]
        {
            println!(
                "oxiview-ui-design native smoke passed. All four 3D & External and five Developer Tools pages presented and settled to zero frame requests on exit."
            );
        }
        Ok(())
    }
}
