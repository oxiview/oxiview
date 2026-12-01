use crate::{
    Result,
    probe::{self, IDLE_OPPORTUNITIES, Observation, Port, Watchdog, check_handoff, require},
    view::{ANCHORS, REDUCE_CENTER, RUN_CENTER, SPRING_START, SPRING_Y},
};
use oxiview_app::run_macos_multi_window;
use oxiview_base::Point;
use oxiview_platform::{KeyCode, KeyModifiers, PointerButton, WindowEvent};
use oxiview_platform_macos::{MacOsControl, MacOsPlatform};
use std::{
    thread,
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_millis(8_750);
const POLL: Duration = Duration::from_millis(8);

#[expect(
    clippy::print_stderr,
    reason = "this command reports its results and errors to the terminal"
)]
pub(crate) fn run() -> Result<()> {
    let _watchdog = Watchdog::start("Motion Lab native smoke", LIMIT)?;
    let platform = MacOsPlatform::default()
        .with_metal_drawables()
        .with_presentation_diagnostics();
    let control = platform.control();
    let (window, port) = probe::window();
    let start = Instant::now();
    let worker = thread::Builder::new()
        .name("motion-lab-native-smoke".into())
        .spawn(move || {
            let run = || -> Result<()> {
                let port = port.recv_timeout(Duration::from_secs(3))?;
                Smoke {
                    control: &control,
                    port,
                    deadline: start + LIMIT - Duration::from_millis(250),
                    presented: 0,
                    undisplayed: 0,
                }
                .exercise()
            };
            let result = run();
            if let Err(error) = &result {
                eprintln!("Motion Lab native smoke failed: {error}");
            }
            let exit = control.request_exit();
            result?;
            exit?;
            Ok(())
        })?;
    let application = run_macos_multi_window(platform, vec![window.with_display_sync()]);
    let observed = worker.join().map_err(|_| "Native smoke driver panicked")?;
    application?;
    observed
}

struct Smoke<'a> {
    control: &'a MacOsControl,
    port: Port,
    deadline: Instant,
    presented: u64,
    undisplayed: u64,
}

impl Smoke<'_> {
    fn callbacks(&mut self) -> Result<()> {
        for (_, time) in self
            .control
            .diagnostic_presented_drawables_for_window(self.port.context.window_id())?
        {
            if time.is_finite() && time > 0. {
                self.presented += 1;
            } else if time == 0. {
                self.undisplayed += 1;
            }
        }
        Ok(())
    }

    fn until(
        &mut self,
        label: &str,
        predicate: impl Fn(Observation, u64) -> bool,
    ) -> Result<Observation> {
        while Instant::now() < self.deadline {
            let observed = self.port.inspect()?;
            self.callbacks()?;
            if predicate(observed, self.presented) {
                return Ok(observed);
            }
            thread::sleep(POLL);
        }
        Err(format!("Timed out waiting for {label}").into())
    }

    fn key(&self, code: KeyCode) -> Result<Observation> {
        let timestamp = self.control.diagnostic_now();
        self.port.deliver(
            [true, false]
                .into_iter()
                .map(|pressed| WindowEvent::Key {
                    code,
                    logical: code.us_logical_key(),
                    modifiers: KeyModifiers::default(),
                    pressed,
                    repeat: false,
                    timestamp,
                })
                .collect(),
        )
    }

    fn button(&self, position: Point, pressed: bool) -> WindowEvent {
        WindowEvent::PointerButton {
            position,
            button: PointerButton::Primary,
            pressed,
            timestamp: self.control.diagnostic_now(),
        }
    }

    fn click(&self, point: Point) -> Result<Observation> {
        self.port
            .deliver(vec![self.button(point, true), self.button(point, false)])
    }

    fn exercise(&mut self) -> Result<()> {
        let initial = self.until("initial submission", |state, _| {
            state.submissions > 0 && !state.interval.is_zero()
        })?;
        let point = |x| initial.stage.to_window(Point::new(x, SPRING_Y));
        let first_callback = self.presented;
        let leg = self.click(point(765.))?;
        require(
            (leg.target - 765.).abs() < 0.01,
            "Native pointer click missed the spring track",
        )?;
        if initial.policy.system_reduced {
            self.exercise_system_reduced(initial, leg, first_callback)?;
        } else {
            self.exercise_active_motion(initial, leg, first_callback)?;
        }
        self.check_idle()
    }

    #[expect(
        clippy::print_stdout,
        reason = "this command reports its results and errors to the terminal"
    )]
    fn exercise_system_reduced(
        &mut self,
        initial: Observation,
        leg: Observation,
        first_callback: u64,
    ) -> Result<()> {
        let run = initial.stage.to_window(RUN_CENTER);
        let reduce = initial.stage.to_window(REDUCE_CENTER);
        require(
            leg.policy.reduced
                && !leg.active
                && !leg.puck.active
                && leg.puck.value == leg.target
                && leg.refusals == initial.refusals + 1,
            "System Reduce Motion did not refuse the initial native spring",
        )?;
        let step = self.click(run)?;
        require(
            !step.active && !step.style_active && step.demos.easing == [1.; 4],
            "System Reduce Motion did not refuse native demo playback",
        )?;
        let state = self.click(reduce)?;
        require(
            state.policy.system_reduced
                && state.policy.explicit
                && state.policy.reduced
                && !state.active,
            "Explicit reduction did not coexist with the system preference",
        )?;
        self.until("a displayed reduced-motion update", |value, presented| {
            value.frames > initial.frames
                && value.submissions > initial.submissions
                && presented > first_callback
        })?;
        println!(
            "macOS Reduce Motion enabled. Spring and playback snapped to their targets. Explicit reduction verified. {} refused motions.",
            state.refusals
        );
        Ok(())
    }

    #[expect(
        clippy::print_stdout,
        reason = "this command reports its results and errors to the terminal"
    )]
    fn exercise_active_motion(
        &mut self,
        initial: Observation,
        leg: Observation,
        first_callback: u64,
    ) -> Result<()> {
        let point = |x| initial.stage.to_window(Point::new(x, SPRING_Y));
        let run = initial.stage.to_window(RUN_CENTER);
        let reduce = initial.stage.to_window(REDUCE_CENTER);
        require(leg.puck.active, "First native spring did not start")?;
        self.until("a displayed in-flight spring", |state, presented| {
            state.puck.active
                && state.puck.value > SPRING_START + 200.
                && state.puck.velocity.abs() > 1.
                && state.submissions > initial.submissions
                && presented > first_callback
        })?;
        let retarget = self.click(point(260.))?;
        let continuity = check_handoff(retarget.retarget, "Native mid-flight retarget")?;
        require(
            (retarget.target - 260.).abs() < 0.01,
            "Native retarget missed the spring track",
        )?;
        let second_callback = self.presented;
        self.until(
            "a displayed update in the opposite direction",
            |state, presented| {
                state.puck.active
                    && state.puck.value < continuity.before.value - 15.
                    && state.puck.velocity < -1.
                    && state.submissions > retarget.submissions
                    && presented > second_callback
            },
        )?;
        let settled = self.until("the retarget to settle", |state, _| {
            !state.active && (state.puck.value - 260.).abs() < 0.01
        })?;
        let grabbed = self
            .port
            .deliver(vec![self.button(point(settled.puck.value), true)])?;
        require(grabbed.dragging, "Native pointer press missed the puck")?;
        for x in [310., 370.] {
            thread::sleep(Duration::from_millis(30));
            let moved = self.port.deliver(vec![WindowEvent::PointerMoved {
                position: point(x),
                timestamp: self.control.diagnostic_now(),
            }])?;
            require(
                (moved.puck.value - x).abs() < 0.01,
                "Native puck did not track the drag",
            )?;
        }
        let released = self.port.deliver(vec![self.button(point(370.), false)])?;
        let release = check_handoff(released.release, "Native drag release")?;
        require(
            !released.dragging && released.target == ANCHORS[1] && release.after.velocity > 0.,
            "Native release did not aim toward the right anchor",
        )?;
        let start = self.click(run)?;
        require(
            start.active && start.style_active,
            "Native Run demos did not start playback",
        )?;
        let release_callback = self.presented;
        self.until(
            "a displayed drag release and advancing demos",
            |state, presented| {
                state.puck.value > released.puck.value + 10.
                    && state.demos.easing[0] > 0.
                    && state.submissions > released.submissions
                    && presented > release_callback
            },
        )?;
        let explicit = self.click(reduce)?;
        require(
            explicit.policy.explicit
                && explicit.policy.reduced
                && !explicit.active
                && explicit.reduced_active > 0
                && explicit.puck.value == ANCHORS[1]
                && explicit.demos.easing == [1.; 4],
            "Native Reduce Motion did not end active playback",
        )?;
        let refused = self.key(KeyCode::ArrowLeft)?;
        require(
            !refused.active
                && refused.puck.value == ANCHORS[0]
                && refused.refusals == explicit.refusals + 1,
            "Native Reduce Motion did not refuse a new leg",
        )?;
        let reduced_callback = self.presented;
        self.until("a displayed reduced-motion update", |state, presented| {
            !state.active
                && state.submissions > explicit.submissions
                && presented > reduced_callback
        })?;
        println!(
            "Mid-flight retarget velocity {:.1} pt/s. Drag release velocity {:.1} pt/s. Explicit reduction verified, {} refused motions.",
            continuity.after.velocity, release.after.velocity, refused.refusals
        );
        Ok(())
    }

    #[expect(
        clippy::print_stdout,
        reason = "this command reports its results and errors to the terminal"
    )]
    fn check_idle(&mut self) -> Result<()> {
        // Allow already scheduled presentation feedback to arrive before the idle interval.
        let pre_idle = self.port.inspect()?;
        thread::sleep(pre_idle.interval.saturating_mul(4));
        let idle = self.port.inspect()?;
        self.callbacks()?;
        let displayed = self.presented;
        let undisplayed = self.undisplayed;
        let backend_events = self.control.frame_events()?;
        let quiet = idle.interval.saturating_mul(IDLE_OPPORTUNITIES + 1);
        require(
            !idle.active && !idle.interval.is_zero() && Instant::now() + quiet < self.deadline,
            "Native smoke lacks time for 120 measured refresh intervals",
        )?;
        let cpu_start = self.control.diagnostic_cpu_time()?;
        let quiet_start = Instant::now();
        thread::sleep(quiet);
        let idle_seconds = quiet_start.elapsed().as_secs_f64();
        let cpu_percent = self
            .control
            .diagnostic_cpu_time()?
            .checked_sub(cpu_start)
            .ok_or("CPU time moved backwards")?
            .as_secs_f64()
            / idle_seconds
            * 100.0;
        let after = self.port.inspect()?;
        self.callbacks()?;
        let events = self.control.frame_events()? - backend_events;
        let submissions = after.submissions - idle.submissions;
        let callbacks = self.presented - displayed + self.undisplayed - undisplayed;
        require(
            events == 0 && submissions == 0 && callbacks == 0 && after.frames == idle.frames,
            &format!(
                "Native idle produced {events} frame events, {submissions} submissions, and {callbacks} presentation callbacks"
            ),
        )?;
        println!(
            "Motion Lab native smoke passed. {} frame events, {} submissions, {} positive Metal presentations, {} callbacks with zero presentation time. Idle for {idle_seconds:.3} s (at least {IDLE_OPPORTUNITIES} refresh intervals) used {cpu_percent:.3}% process CPU and produced {events} frame events, {submissions} submissions, and {callbacks} presentation callbacks.",
            after.frames, after.submissions, self.presented, self.undisplayed
        );
        self.key(KeyCode::Escape)?;
        Ok(())
    }
}
