//! Bounded macOS journey observing presented Metal drawables and submitted child-view geometry.

use crate::{
    Result,
    app::{Lab, Mode},
    app_error,
    probe::{self, Port, Sample, require},
};
use oxiview::{
    AppWindow, FramePolicy, Point,
    desktop::{KeyCode, KeyModifiers, WindowEvent},
};
use oxiview_app::run_macos_multi_window;
use oxiview_platform_macos::{MacOsControl, MacOsPlatform};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub(crate) fn interactive() -> Result<()> {
    let window = AppWindow::try_new(probe::attributes(), |ctx| {
        Lab::window(ctx).map_err(app_error)
    })
    .with_display_sync();
    run_macos_multi_window(
        MacOsPlatform::default().with_metal_drawables(),
        vec![window],
    )?;
    Ok(())
}

pub(crate) fn smoke() -> Result<()> {
    let (done, watch) = mpsc::channel::<()>();
    let watchdog = thread::Builder::new()
        .name("compositing-smoke-watchdog".into())
        .spawn(move || {
            if watch.recv_timeout(Duration::from_secs(14)) == Err(mpsc::RecvTimeoutError::Timeout) {
                #[expect(
                    clippy::print_stderr,
                    reason = "report the native smoke watchdog failure before terminating"
                )]
                {
                    eprintln!("Compositing Lab native smoke exceeded 14 seconds");
                }
                std::process::exit(1);
            }
        })?;
    let backend = MacOsPlatform::default()
        .with_metal_drawables()
        .with_presentation_diagnostics();
    let control = backend.control();
    let (window, port) = probe::observed_window();
    let worker = thread::Builder::new()
        .name("compositing-native-smoke".into())
        .spawn(move || {
            let result = port
                .recv_timeout(Duration::from_secs(3))
                .map_err(Into::into)
                .and_then(|port| {
                    Smoke {
                        port,
                        control: &control,
                        deadline: Instant::now() + Duration::from_secs(11),
                    }
                    .exercise()
                });
            let exit = control.request_exit();
            result?;
            exit?;
            Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
        })?;
    let application = run_macos_multi_window(backend, vec![window]);
    let result = worker.join().map_err(|_| "native smoke panicked")?;
    drop(done);
    watchdog.join().map_err(|_| "watchdog panicked")?;
    application?;
    result
}

struct Smoke<'a> {
    port: Port,
    control: &'a MacOsControl,
    deadline: Instant,
}
impl Smoke<'_> {
    fn until(&self, label: &str, mut check: impl FnMut(&Sample) -> Result<bool>) -> Result<Sample> {
        while Instant::now() < self.deadline {
            let sample = self.port.inspect()?;
            if check(&sample)? {
                return Ok(sample);
            }
            thread::sleep(Duration::from_millis(10));
        }
        Err(format!("Timed out waiting for {label}").into())
    }
    fn key(&self, code: KeyCode, shift: bool) -> Result<Sample> {
        let events = [true, false].map(|pressed| WindowEvent::Key {
            code,
            logical: code.us_logical_key(),
            modifiers: KeyModifiers {
                shift,
                ..Default::default()
            },
            pressed,
            repeat: false,
            timestamp: self.control.diagnostic_now(),
        });
        self.port.deliver(events.into())
    }

    fn exercise(&self) -> Result<()> {
        use KeyCode::*;
        let initial = self.until("first displayed viewport", |s| {
            Ok(s.state.submissions > 0
                && self
                    .control
                    .diagnostic_presented_drawables_for_window(self.port.context.window_id())?
                    .iter()
                    .any(|(_, t)| *t > 0.))
        })?;
        let moving = self.key(KeyI, false)?;
        if !initial.state.reduced {
            require(
                moving.state.motion && moving.state.policy.continuous_layer().is_some(),
                "Inspector spring or continuous layer missing",
            )?;
            self.until("moving viewport", |s| {
                Ok(s.state.submissions > moving.state.submissions + 2
                    && s.state.camera != moving.state.camera
                    && self
                        .control
                        .diagnostic_presented_drawables_for_window(self.port.context.window_id())?
                        .iter()
                        .any(|(_, time)| *time > 0.))
            })?;
            self.key(KeyI, false)?;
        } else {
            require(
                !moving.state.motion,
                "System Reduce Motion did not settle inspector",
            )?;
        }
        self.key(Digit2, false)?;
        self.until("independent presentations", |s| {
            Ok(s.placement.underlay && s.state.survey.presentations >= 4 && !s.state.motion)
        })?;
        thread::sleep(Duration::from_millis(200));
        let a = self.port.inspect()?;
        thread::sleep(Duration::from_millis(550));
        let b = self.port.inspect()?;
        require(
            b.state.policy == FramePolicy::OnDemand
                && b.state.survey.presentations > a.state.survey.presentations
                && b.state.submissions == a.state.submissions,
            "Game underlay and HUD pacing were coupled",
        )?;
        self.key(KeyS, false)?;
        self.until("single submitted HUD edit", |s| {
            Ok(s.state.survey.speed == 2 && s.state.submissions == b.state.submissions + 1)
        })?;
        self.key(Digit3, false)?;
        self.video()?;
        thread::sleep(Duration::from_millis(350));
        let idle = self.port.inspect()?;
        let events = self.control.frame_events()?;
        thread::sleep(Duration::from_secs(3));
        let after = self.port.inspect()?;
        require(
            after.state.policy == FramePolicy::OnDemand
                && !after.state.transport.playing
                && after.state.submissions == idle.state.submissions
                && after.state.frames == idle.state.frames
                && self.control.frame_events()? == events,
            "Paused video produced idle frames",
        )?;
        #[expect(clippy::print_stdout, reason = "report measured lab smoke outcomes")]
        {
            println!(
                "Compositing Lab native smoke passed. {} independent presentations during quiet HUD interval. Zero UI submissions and frame events over three idle seconds.",
                b.state.survey.presentations - a.state.survey.presentations
            );
        }
        Ok(())
    }
    fn video(&self) -> Result<()> {
        use KeyCode::*;
        self.until("mounted video", |s| {
            Ok(s.state.mode == Some(Mode::Video)
                && s.placement.video.is_some()
                && !s.placement.underlay)
        })?;
        self.key(KeyP, false)?;
        self.until("decoded HEVC playback", |s| {
            Ok(
                s.state.transport.playing
                    && s.state.transport.position > Duration::from_millis(100),
            )
        })?;
        self.key(KeyP, false)?;
        self.key(KeyJ, false)?;
        self.until("paused exact seek", |s| {
            Ok(!s.state.transport.playing
                && s.state.transport.position.abs_diff(Duration::from_secs(1))
                    < Duration::from_millis(45))
        })?;
        self.port.deliver(vec![WindowEvent::Wheel {
            position: Point::new(145., 260.),
            delta_x: 0.,
            delta_y: 140.,
            timestamp: self.control.diagnostic_now(),
        }])?;
        self.until("clipped player", |s| {
            Ok(s.placement.video.is_some_and(|(frame, clip)| {
                frame.origin().y() < clip.origin().y() && clip.size().height() > 0.
            }))
        })?;
        for _ in 0..14 {
            let prior = self.port.inspect()?.state.submissions;
            self.key(Tab, false)?;
            let sample = self.until("Tab focus submission", |s| Ok(s.state.submissions > prior))?;
            if sample.placement.focused {
                self.key(Tab, false)?;
                self.until("Tab to transport", |s| Ok(!s.placement.focused))?;
                self.key(Tab, true)?;
                self.until("Shift+Tab to player", |s| Ok(s.placement.focused))?;
                self.key(Tab, true)?;
                self.until("Shift+Tab to canvas", |s| Ok(!s.placement.focused))?;
                return Ok(());
            }
        }
        Err("Tab traversal missed the mounted player".into())
    }
}
