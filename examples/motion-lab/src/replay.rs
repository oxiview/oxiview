use crate::{
    Result,
    probe::{self, IDLE_OPPORTUNITIES, Observation, Port, check_handoff, require},
    view::{ANCHORS, REDUCE_CENTER, RUN_CENTER, SPRING_START, SPRING_Y},
};
use oxiview_app::{HeadlessOutput, run_headless_multi_window};
use oxiview_base::Point;
use oxiview_platform::{KeyCode, PointerButton, SystemPreferences};
use oxiview_platform_headless::{Driver, HeadlessPlatform, KeyAction, WaitKind};
use oxiview_style::motion::TimelinePhase::{Active, Finished, Pending};
use std::{thread, time::Duration};

const TICK: Duration = Duration::from_millis(16);

#[derive(Clone, Copy)]
pub(crate) enum Scenario {
    Full,
    #[cfg(test)]
    Midflight,
    #[cfg(test)]
    MidflightDark,
}

pub(crate) fn run(scenario: Scenario) -> Result<HeadlessOutput> {
    let _watchdog = probe::Watchdog::start("Headless Motion Lab", Duration::from_secs(30))?;
    let (backend, driver) = HeadlessPlatform::new_with_preferences(
        TICK,
        SystemPreferences {
            reduced_motion: Some(false),
            ..SystemPreferences::default()
        },
    )?;
    let (window, port) = probe::window();
    let driver_thread = thread::Builder::new()
        .name("motion-lab-replay".into())
        .spawn(move || {
            let port = port.recv_timeout(Duration::from_secs(5))?;
            let output = port
                .context
                .headless_output()
                .ok_or("Headless output unavailable")?;
            let replay = Replay { driver, port };
            let result = replay.exercise(scenario);
            let close = replay
                .driver
                .request_user_close(replay.port.context.window_id());
            result?;
            close?;
            Ok(output)
        })?;

    let application = run_headless_multi_window(backend, vec![window], |_, _| Ok(()));
    let observed = driver_thread
        .join()
        .map_err(|_| "Motion Lab replay driver panicked")?;
    application?;
    observed
}

struct Replay {
    driver: Driver,
    port: Port,
}

impl Replay {
    fn observe(&self) -> Result<Observation> {
        let state = self.port.inspect()?;
        // The wake receipt follows earlier FIFO input and any frame it preceded.
        // Waiting for the endpoint after the receipt lets the next frame arm.
        self.driver
            .wait_until_blocked(self.port.context.window_id(), WaitKind::Event)?;
        Ok(state)
    }

    fn step(&self) -> Result<Observation> {
        self.driver.advance_by(TICK)?;
        self.observe()
    }

    fn button(&self, point: Point, pressed: bool) -> Result<()> {
        self.driver.pointer_button(
            self.port.context.window_id(),
            PointerButton::Primary,
            pressed,
            point,
            None,
        )?;
        Ok(())
    }

    fn click(&self, point: Point) -> Result<Observation> {
        self.button(point, true)?;
        self.button(point, false)?;
        self.observe()
    }

    fn key(&self, code: KeyCode) -> Result<Observation> {
        let id = self.port.context.window_id();
        self.driver.key(id, code, KeyAction::Press, None)?;
        self.driver.key(id, code, KeyAction::Release, None)?;
        self.observe()
    }

    fn preferences(&self, reduce: bool) -> Result<Observation> {
        self.driver.preferences_changed(
            self.port.context.window_id(),
            SystemPreferences {
                reduced_motion: Some(reduce),
                ..SystemPreferences::default()
            },
        )?;
        self.observe()
    }

    fn settle(&self) -> Result<Observation> {
        for _ in 0..160 {
            let frame = self.step()?;
            if !frame.active {
                return Ok(frame);
            }
        }
        Err("Motion did not settle within 160 frame opportunities".into())
    }

    fn exercise(&self, scenario: Scenario) -> Result<()> {
        // The CPU renderer presents the initial resize without arming a vsync.
        let mut start = self.observe()?;
        if start.submissions == 0 {
            for _ in 0..100 {
                thread::sleep(Duration::from_millis(2));
                start = self.observe()?;
                if start.submissions > 0 {
                    break;
                }
            }
        }
        require(
            start.submissions > 0 && !start.policy.reduced && !start.active,
            "Expected an idle initial CPU frame",
        )?;
        let point = |x| start.stage.to_window(Point::new(x, SPRING_Y));

        require(
            self.click(start.stage.to_window(RUN_CENTER))?.style_active,
            "Run demos did not start the retained style transition",
        )?;
        let initial_leg = self.click(point(765.))?;
        require(
            initial_leg.puck.active && initial_leg.target == 765.,
            "Track click did not start the spring",
        )?;

        for _ in 0..25 {
            self.step()?;
        }
        let before = self.observe()?;
        require(
            before.puck.active && before.puck.value > SPRING_START + 100.,
            "First spring leg did not travel",
        )?;
        let retarget = self.click(point(260.))?;
        let continuity = check_handoff(retarget.retarget, "Mid-flight pointer retarget")?;
        require(
            retarget.target == 260. && continuity.after.velocity > 1.,
            "Retarget must preserve the spring's rightward velocity as it changes destination",
        )?;

        for _ in 0..10 {
            self.step()?;
        }
        let mid = self.observe()?;
        require(
            mid.puck.active && mid.puck.value < before.puck.value - 25. && mid.puck.velocity < -1.,
            "Second spring leg did not travel",
        )?;
        require(
            mid.demos
                .easing
                .into_iter()
                .all(|value| (0. ..1.).contains(&value))
                && mid.demos.easing[1] < mid.demos.easing[0]
                && mid.demos.easing[0] < mid.demos.easing[2],
            "Timed easing markers did not separate at the same elapsed time",
        )?;
        require(
            mid.demos.phases == [Finished, Active, Active, Active, Finished, Active, Pending]
                && mid.demos.clips[0] == 1.
                && mid.demos.clips[6] == 0.,
            "Sequence, parallel, and stagger did not produce distinct clip phases",
        )?;
        require(
            mid.submissions > start.submissions + 20,
            "CPU renderer missed the active frames",
        )?;
        match scenario {
            #[cfg(test)]
            Scenario::Midflight => return Ok(()),
            #[cfg(test)]
            Scenario::MidflightDark => {
                use oxiview_platform::SystemAppearance;
                self.driver.preferences_changed(
                    self.port.context.window_id(),
                    SystemPreferences {
                        appearance: Some(SystemAppearance::Dark),
                        reduced_motion: Some(false),
                        ..SystemPreferences::default()
                    },
                )?;
                let flipped = self.observe()?;
                require(
                    flipped.puck.value == mid.puck.value && flipped.target == mid.target,
                    "Appearance change moved the spring",
                )?;
                self.step()?;
                return Ok(());
            }
            Scenario::Full => {}
        }

        let (release_velocity, refusals) = self.exercise_drag_and_policies(start.stage)?;
        self.check_idle(continuity.after.velocity, release_velocity, refusals)
    }

    fn exercise_drag_and_policies(&self, stage: crate::view::Stage) -> Result<(f64, u64)> {
        let point = |x| stage.to_window(Point::new(x, SPRING_Y));
        let settled = self.settle()?;
        require(
            settled.puck.value == 260. && settled.demos.easing == [1.; 4],
            "The spring and demos did not reach their targets",
        )?;
        self.button(point(settled.puck.value), true)?;
        require(self.observe()?.dragging, "Pointer press missed the puck")?;
        for x in [310., 370.] {
            self.step()?;
            self.driver
                .pointer_moved(self.port.context.window_id(), point(x), None)?;
            require(
                self.observe()?.puck.value == x,
                "Puck did not track the drag",
            )?;
        }
        self.button(point(370.), false)?;
        let released = self.observe()?;
        let handoff = check_handoff(released.release, "Drag release")?;
        require(
            !released.dragging && released.target == ANCHORS[1] && handoff.after.velocity > 0.,
            "Release did not carry the drag toward the right anchor",
        )?;
        require(
            self.step()?.puck.value > released.puck.value,
            "Released puck did not move",
        )?;

        let system = self.preferences(true)?;
        require(
            system.policy.system_reduced
                && system.policy.reduced
                && !system.policy.explicit
                && !system.active
                && system.puck.value == ANCHORS[1]
                && system.reduced_active == 1,
            "System preference did not finish active motion",
        )?;
        let refused = self.key(KeyCode::ArrowLeft)?;
        require(
            refused.puck.value == ANCHORS[0] && refused.refusals == 1 && !refused.active,
            "System Reduce Motion did not refuse a new spring",
        )?;

        self.preferences(false)?;
        require(
            self.key(KeyCode::Space)?.active,
            "Space did not restart demos",
        )?;
        self.step()?;
        let explicit = self.click(stage.to_window(REDUCE_CENTER))?;
        require(
            explicit.policy.explicit
                && explicit.policy.reduced
                && !explicit.policy.system_reduced
                && !explicit.active
                && explicit.reduced_active == 2,
            "The Reduce Motion button did not end playback and its style transition",
        )?;
        let refused = self.click(stage.to_window(RUN_CENTER))?;
        require(
            !refused.active
                && !refused.style_active
                && refused.refusals == 2
                && refused.demos.easing == [1.; 4],
            "Explicit Reduce Motion did not refuse playback and its style transition",
        )?;

        Ok((handoff.after.velocity, refused.refusals))
    }

    #[expect(
        clippy::print_stdout,
        reason = "this command reports its results and errors to the terminal"
    )]
    fn check_idle(
        &self,
        retarget_velocity: f64,
        release_velocity: f64,
        refusals: u64,
    ) -> Result<()> {
        // Let the last input draw once. Tick every virtual display boundary after it.
        let idle = self.settle()?;
        let before_idle = self.driver.counters(self.port.context.window_id())?;
        for _ in 0..IDLE_OPPORTUNITIES {
            self.driver.advance_by(TICK)?;
        }
        let after_idle = self.observe()?;
        let frame_events =
            self.driver.counters(self.port.context.window_id())?.frames - before_idle.frames;
        let submissions = after_idle.submissions - idle.submissions;
        require(
            frame_events == 0 && submissions == 0 && after_idle.frames == idle.frames,
            "Idle window still receives frame events or submits frames",
        )?;
        println!(
            "Motion Lab headless passed. Mid-flight retarget velocity {:.1} pt/s. Drag release velocity {:.1} pt/s. System and explicit reduction verified, {} refused motions. {} frame events and {} CPU submissions. Idle over {IDLE_OPPORTUNITIES} opportunities: {frame_events} frame events, {submissions} submissions.",
            retarget_velocity, release_velocity, refusals, idle.frames, idle.submissions
        );
        Ok(())
    }
}
