use crate::{
    app_error,
    probe::{MotionPolicy, Observation, Request},
    view::{self, ANCHORS, Control, LabView, SIZE, SPRING_LIMITS, SPRING_START, Stage},
};
use oxiview_base::{Point, Size};
use oxiview_core::ReducedMotionPolicy;
use oxiview_platform::{
    KeyCode, KeyModifiers, PhysicalSize, PlatformCommand, PointerButton, SystemPreferences,
    WindowEvent, WindowWaker,
};
use oxiview_style::motion::{
    DragMotion, Easing, Motion, MotionSample, MotionSpec, Spring, Timeline, TimelinePhase,
};
use oxiview_window::{Application, Error, FrameSubmission, FrameTiming, PaintedScene, Scheduler};
use std::{sync::mpsc::Receiver, time::Duration};

const EASING_DURATION: Duration = Duration::from_millis(1_200);
const CLIP_LENGTHS: [u64; 7] = [500, 500, 650, 650, 480, 480, 480];
const EASING_CURVES: [Easing; 4] = [
    Easing::Linear,
    Easing::EaseIn,
    Easing::EaseOut,
    Easing::EaseInOut,
];

fn timed(duration: Duration, easing: Easing) -> MotionSpec {
    MotionSpec::Timed { duration, easing }
}

fn spring() -> MotionSpec {
    MotionSpec::Spring(Spring {
        stiffness: 160.,
        damping: 21.,
        position_epsilon: 0.08,
        velocity_epsilon: 0.8,
        ..Spring::default()
    })
}

struct Playback {
    easing: [Motion; 4],
    clips: [Motion; 7],
    timeline: Timeline,
    start: Option<Duration>,
    finished: bool,
}

impl Playback {
    fn new() -> Result<Self, Error> {
        let clip = |index: usize| Timeline::clip(Duration::from_millis(CLIP_LENGTHS[index]));
        let timeline = Timeline::parallel(vec![
            Timeline::sequence(vec![clip(0), clip(1)]).map_err(app_error)?,
            Timeline::parallel(vec![clip(2), clip(3)]).map_err(app_error)?,
            Timeline::stagger(Duration::from_millis(300), vec![clip(4), clip(5), clip(6)])
                .map_err(app_error)?,
        ])
        .map_err(app_error)?;
        Ok(Self {
            easing: EASING_CURVES
                .map(|curve| (EASING_DURATION, curve))
                .into_iter()
                .map(|(duration, curve)| unit_motion(duration, curve))
                .collect::<Result<Vec<_>, _>>()?
                .try_into()
                .map_err(|_| app_error("Expected four easing motions"))?,
            clips: CLIP_LENGTHS
                .into_iter()
                .map(|millis| unit_motion(Duration::from_millis(millis), Easing::EaseInOut))
                .collect::<Result<Vec<_>, _>>()?
                .try_into()
                .map_err(|_| app_error("Expected seven clip motions"))?,
            timeline,
            start: None,
            finished: false,
        })
    }

    fn play(&mut self, at: Duration, reduced: bool) {
        self.start = (!reduced).then_some(at);
        self.finished = reduced;
    }

    fn finish(&mut self) {
        if self.start.take().is_some() {
            self.finished = true;
        }
    }

    fn sample(&mut self, at: Duration) -> DemoSample {
        if let Some(start) = self.start {
            let elapsed = at.saturating_sub(start);
            if elapsed >= EASING_DURATION.max(self.timeline.duration()) {
                self.finish();
            } else {
                let easing = std::array::from_fn(|index| self.easing[index].sample(elapsed).value);
                let mut clips = [0.; 7];
                let mut phases = [TimelinePhase::Pending; 7];
                for clip in self.timeline.sample(elapsed) {
                    clips[clip.index] = self.clips[clip.index].sample(clip.elapsed).value;
                    phases[clip.index] = clip.phase;
                }
                return DemoSample {
                    easing,
                    clips,
                    phases,
                };
            }
        }
        let value = f64::from(u8::from(self.finished));
        let phase = if self.finished {
            TimelinePhase::Finished
        } else {
            TimelinePhase::Pending
        };
        DemoSample {
            easing: [value; 4],
            clips: [value; 7],
            phases: [phase; 7],
        }
    }
}

fn unit_motion(duration: Duration, easing: Easing) -> Result<Motion, Error> {
    let mut motion = Motion::new(0.).map_err(app_error)?;
    motion
        .retarget(1., timed(duration, easing), Duration::ZERO)
        .map_err(app_error)?;
    Ok(motion)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct DemoSample {
    pub easing: [f64; 4],
    pub clips: [f64; 7],
    pub phases: [TimelinePhase; 7],
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Handoff {
    pub before: MotionSample,
    pub after: MotionSample,
}

struct Drag {
    motion: DragMotion,
    grab_offset: f64,
}

pub(crate) struct Lab {
    view: LabView,
    viewport: Size,
    stage: Stage,
    spring: Motion,
    target: f64,
    displayed: MotionSample,
    drag: Option<Drag>,
    playback: Playback,
    demos: DemoSample,
    alternate: bool,
    at: Duration,
    policy: MotionPolicy,
    close: bool,
    probe: Option<Receiver<Request>>,
    observation: Observation,
}

impl Lab {
    pub(crate) fn new(probe: Option<Receiver<Request>>) -> Result<Self, Error> {
        let spring = Motion::new(SPRING_START).map_err(app_error)?;
        let displayed = spring.sample(Duration::ZERO);
        let mut playback = Playback::new()?;
        let demos = playback.sample(Duration::ZERO);
        let stage = Stage::new(SIZE);
        let mut app = Self {
            view: LabView::new()?,
            viewport: SIZE,
            stage,
            spring,
            target: SPRING_START,
            displayed,
            drag: None,
            playback,
            demos,
            alternate: false,
            at: Duration::ZERO,
            policy: MotionPolicy::default(),
            close: false,
            probe,
            observation: Observation::new(stage, displayed, demos),
        };
        app.sample_scene(Duration::ZERO)?;
        Ok(app)
    }

    fn retarget(&mut self, target: f64, at: Duration) -> Result<(), Error> {
        let before = self.spring.sample(at);
        self.target = target;
        if self.policy.reduced {
            self.spring = Motion::new(target).map_err(app_error)?;
            self.observation.refusals += 1;
        } else {
            self.spring
                .retarget(target, spring(), at)
                .map_err(app_error)?;
            if before.active {
                self.observation.retarget = Some(Handoff {
                    before,
                    after: self.spring.sample(at),
                });
            }
        }
        self.sample_scene(at)
    }

    fn release(&mut self, at: Duration) -> Result<(), Error> {
        let Some(drag) = self.drag.take() else {
            return Ok(());
        };
        let before = drag.motion.sample(at);
        let [left, right] = ANCHORS;
        let choose_right = if before.velocity.abs() > 90. {
            before.velocity > 0.
        } else {
            before.value > (left + right) / 2.
        };
        self.target = if choose_right { right } else { left };
        if self.policy.reduced {
            self.spring = Motion::new(self.target).map_err(app_error)?;
            self.observation.refusals += 1;
        } else {
            self.spring = drag
                .motion
                .release(self.target, spring(), at)
                .map_err(app_error)?;
            self.observation.release = Some(Handoff {
                before,
                after: self.spring.sample(at),
            });
        }
        self.sample_scene(at)
    }

    fn abandon_drag(&mut self, at: Duration) -> Result<(), Error> {
        if let Some(drag) = self.drag.take() {
            self.target = drag.motion.sample(at).value;
            self.spring = Motion::new(self.target).map_err(app_error)?;
            self.sample_scene(at)?;
        }
        Ok(())
    }

    fn update_drag(&mut self, point: Point, at: Duration) -> Result<(), Error> {
        if let Some(drag) = &mut self.drag {
            let [left, right] = SPRING_LIMITS;
            let value = (self.stage.design_x(point.x()) - drag.grab_offset).clamp(left, right);
            // A button-up at the last move's position keeps that motion's velocity.
            if drag.motion.sample(at).value != value {
                drag.motion.update(value, at).map_err(app_error)?;
            }
            self.sample_scene(at)?;
        }
        Ok(())
    }

    fn run_demos(&mut self, at: Duration) -> Result<(), Error> {
        self.playback.play(at, self.policy.reduced);
        if self.policy.reduced {
            self.observation.refusals += 1;
        }
        self.alternate = !self.alternate;
        self.view
            .tree
            .transition_style(
                self.view.run,
                view::run_style(self.alternate, self.view.tree.linear_palette()),
                timed(Duration::from_millis(350), Easing::EaseOut),
            )
            .map_err(app_error)?;
        self.sample_scene(at)
    }

    fn toggle_policy(&mut self, at: Duration) -> Result<(), Error> {
        self.policy.explicit = !self.policy.explicit;
        let policy = if self.policy.explicit {
            ReducedMotionPolicy::Always
        } else {
            ReducedMotionPolicy::System
        };
        self.view
            .tree
            .set_reduced_motion_policy(policy)
            .map_err(app_error)?;
        self.view
            .tree
            .transition_style(
                self.view.reduce,
                view::reduce_style(self.policy.explicit, self.view.tree.linear_palette()),
                timed(Duration::from_millis(220), Easing::EaseOut),
            )
            .map_err(app_error)?;
        self.sync_policy(at)
    }

    fn sync_policy(&mut self, at: Duration) -> Result<(), Error> {
        self.policy.reduced = self.view.tree.reduced_motion();
        self.view
            .label_policy(self.policy.explicit, self.policy.reduced)?;
        if self.policy.reduced {
            if self.playback.start.is_some()
                || (self.drag.is_none() && self.spring.sample(at).active)
            {
                self.observation.reduced_active += 1;
            }
            self.playback.finish();
            if self.drag.is_none() {
                self.spring = Motion::new(self.target).map_err(app_error)?;
            }
        }
        self.sample_scene(at)
    }

    fn sample_scene(&mut self, at: Duration) -> Result<(), Error> {
        self.at = self.at.max(at);
        self.displayed = match &self.drag {
            Some(drag) => drag.motion.sample(self.at),
            None => self.spring.sample(self.at),
        };
        self.demos = self.playback.sample(self.at);
        self.view.spring(self.displayed.value, self.target)?;
        self.view.samples(self.demos.easing, self.demos.clips)
    }

    fn event_input(&mut self, event: &WindowEvent) -> Result<bool, Error> {
        if let WindowEvent::Resized {
            physical_size,
            scale_factor,
            ..
        } = event
            && physical_size.width > 0
            && physical_size.height > 0
        {
            self.viewport = Size::new(
                f64::from(physical_size.width) / scale_factor,
                f64::from(physical_size.height) / scale_factor,
            );
            self.stage = Stage::new(self.viewport);
            self.view.place(self.stage)?;
        }

        let prior_palette = matches!(event, WindowEvent::PreferencesChanged { .. })
            .then(|| self.view.tree.linear_palette());
        let dispatch = self
            .view
            .tree
            .dispatch(event, self.viewport, |_, _, _| {})
            .map_err(app_error)?;
        let mut changed = self.apply_control(event)? || dispatch.changed;
        match event {
            WindowEvent::Frame {
                predicted_presentation_timestamp,
                refresh_interval,
            } => {
                self.observation.frames += 1;
                self.observation.interval = *refresh_interval;
                self.sample_scene(*predicted_presentation_timestamp)?;
            }
            WindowEvent::Resized {
                predicted_presentation_timestamp,
                refresh_interval,
                ..
            } => {
                self.observation.interval = *refresh_interval;
                self.sample_scene(*predicted_presentation_timestamp)?;
            }
            WindowEvent::PointerButton {
                button: PointerButton::Primary,
                pressed,
                position,
                timestamp,
            } => {
                self.pointer_button(*pressed, *position, *timestamp)?;
            }
            WindowEvent::PointerMoved {
                position,
                timestamp,
            } => {
                self.update_drag(*position, (*timestamp).max(self.at))?;
            }
            WindowEvent::PointerInterrupted { timestamp }
            | WindowEvent::ActivationChanged {
                active: false,
                timestamp,
            }
            | WindowEvent::VisibilityChanged {
                visible: false,
                timestamp,
            } => {
                self.abandon_drag((*timestamp).max(self.at))?;
            }
            WindowEvent::Key {
                code,
                modifiers,
                pressed: true,
                repeat: false,
                timestamp,
                ..
            } if *modifiers == KeyModifiers::default() && !dispatch.key_handled => {
                let at = (*timestamp).max(self.at);
                match code {
                    KeyCode::Space => self.run_demos(at)?,
                    KeyCode::KeyR => self.toggle_policy(at)?,
                    KeyCode::ArrowLeft | KeyCode::ArrowRight if self.drag.is_none() => {
                        self.retarget(ANCHORS[usize::from(*code == KeyCode::ArrowRight)], at)?;
                    }
                    KeyCode::Escape => self.close = true,
                    _ => {}
                }
            }
            WindowEvent::PreferencesChanged { preferences } => {
                self.policy.system_reduced = preferences.reduced_motion == Some(true);
                if prior_palette != Some(self.view.tree.linear_palette()) {
                    self.view
                        .repaint_controls(self.alternate, self.policy.explicit)?;
                }
                self.sync_policy(self.at)?;
                changed = true;
            }
            _ => {}
        }
        Ok(changed)
    }

    fn apply_control(&mut self, event: &WindowEvent) -> Result<bool, Error> {
        if let Some(control) = self.view.take_action() {
            let at = match event {
                WindowEvent::PointerButton { timestamp, .. }
                | WindowEvent::Key { timestamp, .. } => self.at.max(*timestamp),
                _ => self.at,
            };
            match control {
                Control::Run => self.run_demos(at)?,
                Control::Reduce => self.toggle_policy(at)?,
            }
            return Ok(true);
        }
        Ok(false)
    }

    fn pointer_button(
        &mut self,
        pressed: bool,
        position: Point,
        timestamp: Duration,
    ) -> Result<(), Error> {
        let at = timestamp.max(self.at);
        if pressed {
            let hit = self.view.tree.hit_test(position).map_err(app_error)?;
            if hit == Some(self.view.puck) {
                let [left, right] = SPRING_LIMITS;
                let value = self.displayed.value.clamp(left, right);
                self.drag = Some(Drag {
                    motion: DragMotion::new(value, at).map_err(app_error)?,
                    grab_offset: self.stage.design_x(position.x()) - value,
                });
                self.target = value;
                self.sample_scene(at)?;
            } else if hit == Some(self.view.track) {
                let [left, right] = SPRING_LIMITS;
                self.retarget(self.stage.design_x(position.x()).clamp(left, right), at)?;
            }
        } else if self.drag.is_some() {
            self.update_drag(position, at)?;
            self.release(at)?;
        }
        Ok(())
    }

    fn publish_demand(&self, scheduler: &mut Scheduler) {
        let mut demand = self.view.tree.frame_demand();
        demand.style_animation |=
            (self.drag.is_none() && self.displayed.active) || self.playback.start.is_some();
        scheduler.set_ui_frame_demand(demand);
    }

    fn read_observation(&self) -> Observation {
        Observation {
            stage: self.stage,
            puck: self.displayed,
            target: self.target,
            demos: self.demos,
            dragging: self.drag.is_some(),
            policy: self.policy,
            active: self.view.tree.frame_demand().style_animation
                || (self.drag.is_none() && self.displayed.active)
                || self.playback.start.is_some(),
            style_active: self.view.tree.frame_demand().style_animation,
            ..self.observation
        }
    }
}

impl Application for Lab {
    fn initialize_preferences(&mut self, preferences: SystemPreferences) -> Result<(), Error> {
        self.policy.system_reduced = preferences.reduced_motion == Some(true);
        self.view
            .tree
            .set_system_preferences(preferences)
            .map_err(app_error)?;
        self.view
            .repaint_controls(self.alternate, self.policy.explicit)?;
        self.sync_policy(Duration::ZERO)
    }

    fn event(
        &mut self,
        event: &WindowEvent,
        scheduler: &mut Scheduler,
        _: &WindowWaker,
    ) -> Result<(), Error> {
        let mut changed = self.event_input(event)?;
        if matches!(event, WindowEvent::Wake) {
            while let Some(request) = self.probe.as_ref().and_then(|probe| probe.try_recv().ok()) {
                for event in request.events {
                    changed |= self.event_input(&event)?;
                }
                let _ = request.reply.send(self.read_observation());
            }
        }
        if changed {
            scheduler.invalidate();
        }
        self.publish_demand(scheduler);
        Ok(())
    }

    fn paint(
        &mut self,
        _timing: FrameTiming,
        _size: PhysicalSize,
        scale: f64,
    ) -> Result<PaintedScene, Error> {
        self.view
            .tree
            .paint(self.viewport, scale)
            .map_err(app_error)
    }

    fn flush_platform(&mut self, commands: &mut Vec<PlatformCommand>) -> Result<(), Error> {
        if std::mem::take(&mut self.close) {
            commands.push(PlatformCommand::Close);
        }
        Ok(())
    }

    fn frame_submitted(&mut self, frame: FrameSubmission) {
        self.observation.submissions += 1;
        self.observation.interval = frame.timing.refresh_interval;
    }
}
