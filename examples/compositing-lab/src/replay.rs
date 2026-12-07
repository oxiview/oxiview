//! Deterministic backend input, display intervals, and CPU composition of the interactive lab.

use crate::{
    Result,
    app::Mode,
    probe::{self, Port, Sample, require},
};
use oxiview::{
    FramePolicy, Point, RgbaImage,
    desktop::{KeyCode, KeyModifiers, SystemAppearance, SystemPreferences},
    headless::{HeadlessOutput, HeadlessPlatform, run_headless_multi_window},
};
use oxiview_platform_headless::{Driver, KeyTransition, WaitKind};
use std::{thread, time::Duration};

const TICK: Duration = Duration::from_millis(16);

#[derive(Clone, Copy)]
pub(crate) enum Journey {
    All,
    #[cfg(test)]
    Viewport,
    #[cfg(test)]
    Game,
}

pub(crate) fn run() -> Result<()> {
    capture(Journey::All)?;
    #[expect(
        clippy::print_stdout,
        reason = "report the verified window-free journey"
    )]
    {
        println!(
            "Compositing Lab headless passed. Three modes in Light and Dark, independent HUD updates, clipped player focus and transport. Zero idle frame events and submissions across 120 virtual intervals."
        );
    }
    Ok(())
}

pub(crate) fn capture(journey: Journey) -> Result<RgbaImage> {
    let (platform, driver) = HeadlessPlatform::new_with_preferences(
        TICK,
        SystemPreferences {
            appearance: Some(SystemAppearance::Light),
            reduced_motion: Some(false),
            ..Default::default()
        },
    )?;
    let (window, port) = probe::observed_window();
    let worker = thread::Builder::new()
        .name("compositing-lab-replay".into())
        .spawn(move || {
            let port = port.recv_timeout(Duration::from_secs(8))?;
            let id = port.context.window_id();
            let output = port
                .context
                .headless_output()
                .ok_or("headless output missing")?;
            let replay = Replay {
                driver,
                port,
                output,
            };
            let result = replay.exercise(journey);
            let close = replay.driver.request_user_close(id);
            result?;
            close?;
            replay
                .output
                .snapshot()?
                .image
                .ok_or_else(|| "no CPU submission".into())
        })?;
    let application = run_headless_multi_window(platform, vec![window], |_, _| Ok(()));
    let result = worker.join().map_err(|_| "headless driver panicked")?;
    application?;
    result
}

struct Replay {
    driver: Driver,
    port: Port,
    output: HeadlessOutput,
}
impl Replay {
    fn observe(&self) -> Result<Sample> {
        let state = self.port.inspect()?;
        self.driver
            .wait_until_blocked(self.port.context.window_id(), WaitKind::Event)?;
        Ok(state)
    }
    fn tick(&self) -> Result<Sample> {
        self.driver.advance_by(TICK)?;
        self.observe()
    }
    fn key(&self, code: KeyCode, shift: bool) -> Result<Sample> {
        for pressed in [true, false] {
            self.driver.key_transition(
                self.port.context.window_id(),
                KeyTransition {
                    code,
                    logical: code.us_logical_key(),
                    modifiers: KeyModifiers {
                        shift,
                        ..Default::default()
                    },
                    pressed,
                    repeat: false,
                    timestamp: None,
                },
            )?;
        }
        self.observe()
    }
    fn click(&self, position: Point) -> Result<Sample> {
        for pressed in [true, false] {
            self.driver.pointer_button(
                self.port.context.window_id(),
                oxiview::desktop::PointerButton::Primary,
                pressed,
                position,
                None,
            )?;
        }
        self.observe()
    }
    fn settle(&self) -> Result<Sample> {
        for _ in 0..90 {
            let sample = self.tick()?;
            if !sample.state.motion && self.tick()?.state.submissions == sample.state.submissions {
                return Ok(sample);
            }
        }
        Err("On-demand window did not settle".into())
    }
    fn idle(&self, count: u32) -> Result<()> {
        let before = self.settle()?;
        let id = self.port.context.window_id();
        let start = self.driver.counters(id)?;
        for _ in 0..count {
            self.tick()?;
        }
        let after = self.observe()?;
        let frame_events = self.driver.counters(id)?.frames - start.frames;
        require(
            after.state.policy == FramePolicy::OnDemand
                && frame_events == 0
                && before.state.submissions == after.state.submissions,
            &format!(
                "Idle {:?} produced {} events and {} submissions over {count} intervals",
                after.state.mode,
                frame_events,
                after.state.submissions - before.state.submissions
            ),
        )
    }

    fn exercise(&self, journey: Journey) -> Result<()> {
        use KeyCode::*;
        self.output
            .wait_frame_timeout(0, Duration::from_secs(8))?
            .ok_or("missing initial resize frame")?;
        let initial = self.observe()?;
        require(
            initial.state.mode == Some(Mode::Viewport) && !initial.state.dark,
            "Expected the Light viewport",
        )?;
        match journey {
            #[cfg(test)]
            Journey::Viewport => return Ok(()),
            #[cfg(test)]
            Journey::Game => {
                self.key(Digit2, false)?;
                self.settle()?;
                return self.game_pixels();
            }
            Journey::All => {}
        }
        for dark in [false, true] {
            if dark {
                self.key(KeyD, false)?;
                self.key(Digit1, false)?;
                self.key(KeyA, false)?;
            }
            self.viewport(dark)?;
            self.game(dark)?;
            self.video(dark)?;
            self.idle(120)?;
        }
        Ok(())
    }
    fn viewport(&self, dark: bool) -> Result<()> {
        use KeyCode::*;
        let start = self.tick()?.state;
        require(
            start.dark == dark
                && start.mode == Some(Mode::Viewport)
                && start.policy.continuous_layer().is_some(),
            "Expected active viewport layer",
        )?;
        for _ in 0..3 {
            self.tick()?;
        }
        let end = self.observe()?.state;
        require(
            end.frames == start.frames + 3
                && end.submissions == start.submissions + 3
                && end.camera != start.camera
                && end.layout_passes == start.layout_passes,
            "Viewport lost vsync or laid out its static shell",
        )?;
        let orbit = self.key(KeyO, false)?.state;
        require(
            orbit.camera.yaw != end.camera.yaw
                && self.key(KeyT, false)?.state.camera.pitch != orbit.camera.pitch,
            "Orbit controls missed camera",
        )?;
        require(
            self.key(KeyI, false)?.state.motion,
            "Inspector spring did not start",
        )?;
        self.tick()?;
        self.tick()?;
        require(
            self.key(KeyI, false)?.state.motion,
            "Inspector did not retarget during spring",
        )?;
        let reduced = self.key(KeyR, false)?.state;
        require(
            reduced.reduced && !reduced.motion && reduced.policy == FramePolicy::OnDemand,
            "Reduce motion did not settle the viewport",
        )?;
        self.key(KeyR, false)?;
        self.key(KeyA, false)?;
        self.idle(8)
    }
    fn game(&self, dark: bool) -> Result<()> {
        use KeyCode::*;
        self.click(Point::new(198., 71.))?;
        let a = self.settle()?;
        require(
            a.state.mode == Some(Mode::Game)
                && a.state.dark == dark
                && a.state.policy == FramePolicy::OnDemand
                && a.placement.underlay
                && !a.placement.backdrop_blur
                && a.state.survey.presentations == 0,
            "Missing headless on-demand game underlay",
        )?;
        self.game_pixels()?;
        self.click(Point::new(68., 202.))?;
        let b = self.settle()?;
        require(
            b.state.survey.speed == 2 && b.state.submissions == a.state.submissions + 1,
            "HUD speed change must produce exactly one submission",
        )?;
        self.key(KeyC, false)?;
        require(
            self.settle()?.state.survey.overhead,
            "HUD camera preset did not change",
        )?;
        self.idle(8)
    }
    fn game_pixels(&self) -> Result<()> {
        let id = self.port.context.window_id();
        let rect = self
            .driver
            .underlay_rect(id)?
            .ok_or("missing underlay rectangle")?;
        require(
            rect.size() == crate::app::SIZE,
            "Underlay did not fill the window",
        )?;
        let (_, fallback) = self.port.context.underlay_content().fallback();
        let still = fallback.ok_or("missing fallback")?;
        let image = self.output.snapshot()?.image.ok_or("missing game pixels")?;
        // Sample the crystal below the reticle and two HUD regions using normalized
        // coordinates, so the proof also covers scaling of the straight-sRGB fallback.
        let sample = |img: &RgbaImage, x: f64, y: f64| {
            let column = (x * f64::from(img.width())) as usize;
            let row = (y * f64::from(img.height())) as usize;
            img.pixels().as_chunks::<4>().0[row * img.width() as usize + column]
        };
        let facet = sample(&still, 0.46, 0.55);
        require(
            facet[..3] != crate::minerals::BACKGROUND
                && sample(&image, 0.46, 0.55) == facet
                && sample(&image, 0.08, 0.30) != sample(&still, 0.08, 0.30)
                && sample(&image, 0.50, 0.50) != sample(&still, 0.50, 0.50),
            "CPU composition missed the crystal, HUD card or reticle",
        )
    }
    fn video(&self, dark: bool) -> Result<()> {
        use KeyCode::*;
        self.key(Digit3, false)?;
        let id = self.port.context.window_id();
        let start = self.settle()?;
        require(
            start.state.mode == Some(Mode::Video)
                && start.state.dark == dark
                && !start.placement.underlay
                && self.driver.underlay_rect(id)?.is_none()
                && self.port.context.underlay_content().physical_size().width == 0,
            "Video failed to unmount game surface",
        )?;
        require(
            self.key(KeyP, false)?.state.transport.playing,
            "Play failed",
        )?;
        require(
            self.key(KeyJ, false)?.state.transport.position == Duration::from_secs(1),
            "Seek failed",
        )?;
        require(
            !self.key(KeyM, false)?.state.transport.muted,
            "Mute toggle failed",
        )?;
        require(
            !self.key(KeyP, false)?.state.transport.playing
                && self.key(KeyB, false)?.state.transport.position == Duration::ZERO,
            "Pause/restart failed",
        )?;
        self.driver
            .wheel(id, Point::new(145., 260.), 0., 140., None)?;
        self.observe()?;
        let scrolled = self.settle()?;
        let (frame, clip) = scrolled.placement.video.ok_or("missing player")?;
        require(
            frame.origin().y() < clip.origin().y()
                && clip.size().height() > 0.
                && clip.size().height() < frame.size().height(),
            "Scroll did not clip player",
        )?;
        for _ in 0..14 {
            self.key(Tab, false)?;
            if self.tick()?.placement.focused {
                require(
                    self.driver
                        .native_child_views(id)?
                        .first()
                        .is_some_and(|v| v.focused),
                    "Backend missed native focus",
                )?;
                for (shift, focused) in [(false, false), (true, true), (true, false)] {
                    self.key(Tab, shift)?;
                    require(
                        self.tick()?.placement.focused == focused,
                        "Native Tab handoff failed",
                    )?;
                }
                return Ok(());
            }
        }
        Err("Tab traversal did not reach the native panel".into())
    }
}
