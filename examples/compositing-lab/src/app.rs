//! Window-local ownership of the active surface, retained controls and frame policy.

use crate::{
    Result, app_error,
    chrome::{Actions, Chrome},
    game::Game,
    minerals::Camera,
    pages::{self, Hud, PlayerPanel, Viewport},
    video::Video,
};
use oxiview::{
    AppContext, FramePolicy, HostTurn, LayerId, ManagedWindow, Scope, Signal, Size, ToggleKind,
    UiTree, WindowHost,
    desktop::{KeyCode, KeyModifiers, SystemAppearance, SystemPreferences, WindowEvent},
    input::ReducedMotionPolicy,
    signal,
    style::{
        AppearanceMode, Theme,
        motion::{MotionSpec, Spring},
    },
    text::TextSystem,
    window::{Error, FrameSubmission, FrameTiming},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

pub(crate) const SIZE: Size = Size::new(880., 540.);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Viewport,
    Game,
    Video,
}
#[derive(Clone, Copy)]
pub(crate) enum Action {
    Mode(Mode),
    Appearance,
    Reduce,
    Rotate,
    Orbit,
    Tilt,
    Inspector,
    Speed,
    Preset,
    Play,
    Restart,
    Seek,
    Mute,
}

enum Page {
    Viewport(Viewport),
    Game(Hud, Game),
    Video(PlayerPanel, Video),
}
impl Page {
    fn mode(&self) -> Mode {
        match self {
            Self::Viewport(_) => Mode::Viewport,
            Self::Game(..) => Mode::Game,
            Self::Video(..) => Mode::Video,
        }
    }
    fn unmount(self, tree: &mut UiTree) -> Result<()> {
        let root = match self {
            Self::Viewport(v) => v.root,
            Self::Game(h, g) => {
                g.stop()?;
                h.root
            }
            Self::Video(p, mut v) => {
                v.play(false)?;
                p.root
            }
        };
        tree.remove(root)?;
        Ok(())
    }
}

pub(crate) struct Lab {
    context: AppContext,
    chrome: Chrome,
    actions: Actions,
    selection: Signal<Mode>,
    _scope: Scope,
    page: Option<Page>,
    camera: Rc<Cell<Camera>>,
    layer: LayerId,
    rotating: bool,
    inspector_open: bool,
    dark: bool,
    previous_frame: Option<Duration>,
    telemetry_at: Duration,
    transport_at: Option<Duration>,
    submissions: u64,
    frames: u64,
    score: u32,
}

impl Lab {
    pub(crate) fn window(context: AppContext) -> Result<ManagedWindow<Self>> {
        let native = context.capabilities().native_surface;
        let mut fonts = if native {
            TextSystem::new()
        } else {
            TextSystem::without_system_fonts()
        };
        fonts.register_font(
            include_bytes!("../../../crates/oxiview-text/tests/fonts/NotoSans.ttf").to_vec(),
        )?;
        let mut tree = UiTree::with_text_system(Rc::new(RefCell::new(fonts)))?;
        tree.set_theme(Theme::from_toml(include_str!("theme.toml"))?)?;
        let scope = Scope::new()?;
        let selection = scope.run(|| signal(Mode::Viewport))?;
        let actions = Actions::default();
        let chrome = Chrome::mount(&mut tree, selection, &actions)?;
        let mut lab = Self {
            context,
            chrome,
            actions,
            selection,
            _scope: scope,
            page: None,
            camera: Rc::default(),
            layer: LayerId::allocate(),
            rotating: true,
            inspector_open: true,
            dark: false,
            previous_frame: None,
            telemetry_at: Duration::ZERO,
            transport_at: None,
            submissions: 0,
            frames: 0,
            score: 0,
        };
        lab.switch(&mut tree, Mode::Viewport)?;
        Ok(ManagedWindow::new(tree, SIZE, lab))
    }
    fn switch(&mut self, tree: &mut UiTree, mode: Mode) -> Result<()> {
        if self.page.as_ref().is_some_and(|p| p.mode() == mode) {
            return Ok(());
        }
        if let Some(previous) = self.page.take() {
            previous.unmount(tree)?;
        }
        // A HUD edit commits once while the underlay keeps its own clock.
        tree.set_state_transitions_enabled(mode != Mode::Game)?;
        self.previous_frame = None;
        self.transport_at = None;
        let native = self.context.capabilities().native_surface;
        self.page = Some(match mode {
            Mode::Viewport => {
                self.inspector_open = true;
                Page::Viewport(pages::viewport_page(
                    tree,
                    self.layer,
                    self.camera.clone(),
                    native,
                    &self.actions,
                )?)
            }
            Mode::Game => {
                self.score = 0;
                let game = Game::start(&self.context, tree.reduced_motion())?;
                Page::Game(pages::game_page(tree, &self.context, &self.actions)?, game)
            }
            Mode::Video => {
                let video = Video::open(native)?;
                Page::Video(
                    pages::video_page(tree, video.handle.clone(), native, &self.actions)?,
                    video,
                )
            }
        });
        self.sync(tree)
    }

    fn sync(&mut self, tree: &mut UiTree) -> Result<()> {
        let policy = if matches!(self.page, Some(Page::Viewport(_)))
            && self.rotating
            && !tree.reduced_motion()
        {
            FramePolicy::ContinuousLayer(self.layer)
        } else {
            FramePolicy::OnDemand
        };
        tree.set_frame_policy(policy);
        let name = if policy.is_continuous() {
            "Continuous layer"
        } else {
            "On demand"
        };
        tree.set_text(
            self.chrome.telemetry,
            format!("{name}   /   {} UI submissions", self.submissions),
        )?;
        match &self.page {
            Some(Page::Viewport(v)) => {
                let cam = self.camera.get();
                let state = if policy.is_continuous() {
                    "Rotating"
                } else {
                    "Paused"
                };
                tree.set_text(
                    v.readout,
                    format!(
                        "{state}   /   Yaw {:.0}°   Pitch {:.0}°",
                        cam.yaw.to_degrees().rem_euclid(360.),
                        cam.pitch.to_degrees()
                    ),
                )?;
            }
            Some(Page::Game(h, g)) => {
                let preset = if g.flight.overhead {
                    "Overhead"
                } else {
                    "Orbit"
                };
                tree.set_text(
                    h.readout,
                    format!(
                        "Score {:04}   /   {}×   /   {preset}",
                        self.score, g.flight.speed
                    ),
                )?;
            }
            Some(Page::Video(p, v)) => {
                let (playing, pos) = v.sample();
                let state = if playing { "Playing" } else { "Paused" };
                let audio = if v.muted { "Muted" } else { "Sound on" };
                tree.set_text(
                    p.readout,
                    format!("{state}   /   {:.1} s   /   {audio}", pos.as_secs_f32()),
                )?;
            }
            None => {}
        }
        Ok(())
    }

    fn act(&mut self, action: Action, tree: &mut UiTree, now: Duration) -> Result<()> {
        match action {
            Action::Mode(m) => {
                self.selection.set_if_changed(m)?;
                return self.switch(tree, m);
            }
            Action::Appearance => {
                self.dark = !self.dark;
                tree.set_appearance_mode(if self.dark {
                    AppearanceMode::Dark
                } else {
                    AppearanceMode::Light
                })?;
                self.chrome
                    .appearance
                    .set_checked(tree, ToggleKind::Switch, self.dark)?;
            }
            Action::Reduce => {
                let explicit_reduce = tree.reduced_motion_policy() == ReducedMotionPolicy::System;
                tree.set_reduced_motion_policy(if explicit_reduce {
                    ReducedMotionPolicy::Always
                } else {
                    ReducedMotionPolicy::System
                })?;
                self.motion_policy(tree)?;
            }
            _ => match self.page.as_mut() {
                Some(Page::Viewport(v)) => match action {
                    Action::Rotate => {
                        self.rotating = !self.rotating;
                        self.previous_frame = None;
                    }
                    Action::Orbit | Action::Tilt => {
                        let mut c = self.camera.get();
                        if matches!(action, Action::Orbit) {
                            c.yaw += 0.35;
                        } else {
                            c.pitch = if c.pitch > 0.9 { 0.2 } else { c.pitch + 0.22 };
                        }
                        self.camera.set(c);
                    }
                    Action::Inspector => {
                        self.inspector_open = !self.inspector_open;
                        tree.transition_style(
                            v.inspector,
                            pages::inspector_style(self.inspector_open),
                            MotionSpec::Spring(Spring::default()),
                        )?;
                    }
                    _ => return Ok(()),
                },
                Some(Page::Game(_, g)) => {
                    match action {
                        Action::Speed => g.flight.speed = g.flight.speed % 3 + 1,
                        Action::Preset => g.flight.overhead = !g.flight.overhead,
                        _ => return Ok(()),
                    }
                    self.score += 10;
                    g.update(&self.context)?;
                }
                Some(Page::Video(_, v)) => {
                    match action {
                        Action::Play => v.play(!v.sample().0)?,
                        Action::Restart => v.seek(Duration::ZERO)?,
                        Action::Seek => v.seek(Duration::from_secs(1))?,
                        Action::Mute => v.mute()?,
                        _ => return Ok(()),
                    }
                    // Exact AVKit seeks complete asynchronously. Sample the settled position once
                    // even if the user sought while paused.
                    let sample_again = v.sample().0
                        || (self.context.capabilities().native_surface
                            && matches!(action, Action::Seek | Action::Restart));
                    self.transport_at = sample_again.then_some(now + Duration::from_millis(250));
                }
                None => {}
            },
        }
        self.sync(tree)
    }
    fn motion_policy(&mut self, tree: &mut UiTree) -> Result<()> {
        self.previous_frame = None;
        self.chrome
            .reduced
            .set_checked(tree, ToggleKind::Switch, tree.reduced_motion())?;
        if let Some(Page::Game(_, game)) = &mut self.page {
            game.flight.reduced = tree.reduced_motion();
            game.update(&self.context)?;
        }
        Ok(())
    }

    pub(crate) fn observe(&self, tree: &UiTree) -> crate::probe::State {
        let (speed, overhead, underlay_frames) = match &self.page {
            Some(Page::Game(_, g)) => (g.flight.speed, g.flight.overhead, g.presentations()),
            _ => (0, false, 0),
        };
        let (playing, position, muted) = match &self.page {
            Some(Page::Video(_, v)) => {
                let (playing, pos) = v.sample();
                (playing, pos, v.muted)
            }
            _ => (false, Duration::ZERO, true),
        };
        crate::probe::State {
            mode: self.page.as_ref().map(Page::mode),
            policy: tree.frame_policy(),
            dark: self.dark,
            reduced: tree.reduced_motion(),
            motion: tree.frame_demand().style_animation,
            camera: self.camera.get(),
            frames: self.frames,
            submissions: self.submissions,
            survey: crate::probe::Survey {
                speed,
                overhead,
                presentations: underlay_frames,
            },
            transport: crate::probe::Transport {
                playing,
                position,
                muted,
            },
            layout_passes: tree.diagnostics().layout_passes,
        }
    }
}

fn shortcut(key: KeyCode) -> Option<Action> {
    use KeyCode::*;
    Some(match key {
        Digit1 => Action::Mode(Mode::Viewport),
        Digit2 => Action::Mode(Mode::Game),
        Digit3 => Action::Mode(Mode::Video),
        KeyD => Action::Appearance,
        KeyR => Action::Reduce,
        KeyA => Action::Rotate,
        KeyO => Action::Orbit,
        KeyT => Action::Tilt,
        KeyI => Action::Inspector,
        KeyS => Action::Speed,
        KeyC => Action::Preset,
        KeyP => Action::Play,
        KeyJ => Action::Seek,
        KeyB => Action::Restart,
        KeyM => Action::Mute,
        _ => return None,
    })
}

impl WindowHost for Lab {
    fn event(
        &mut self,
        event: &WindowEvent,
        tree: &mut UiTree,
        turn: &mut HostTurn<'_>,
    ) -> std::result::Result<(), Error> {
        if let Some(Page::Video(_, video)) = &mut self.page {
            video.advance(turn.now);
        }
        let old_deadline = self.transport_at;
        let mut action = self.actions.take();
        if let WindowEvent::Key {
            code,
            modifiers,
            pressed: true,
            repeat: false,
            ..
        } = event
            && *modifiers == KeyModifiers::default()
            && !turn.dispatch.key_handled
        {
            action = shortcut(*code);
        }
        if matches!(event, WindowEvent::Frame { .. }) {
            self.frames += 1;
        }
        if let Some(action) = action {
            self.act(action, tree, turn.now).map_err(app_error)?;
        }
        self.switch(tree, self.selection.get().map_err(app_error)?)
            .map_err(app_error)?;
        if self.transport_at.is_some_and(|at| turn.now >= at) {
            self.sync(tree).map_err(app_error)?;
            self.transport_at = match &self.page {
                Some(Page::Video(_, v)) if v.sample().0 => {
                    Some(turn.now + Duration::from_millis(250))
                }
                _ => None,
            };
        }
        if old_deadline.is_some() && old_deadline != self.transport_at {
            turn.scheduler.cancel_timed_request();
        }
        Ok(())
    }
    fn next_deadline(&self) -> Option<Duration> {
        self.transport_at
    }
    fn preferences_changed(
        &mut self,
        tree: &mut UiTree,
        _: Size,
        prefs: SystemPreferences,
    ) -> std::result::Result<(), Error> {
        if tree.appearance_mode() == AppearanceMode::System {
            self.dark = prefs.appearance == Some(SystemAppearance::Dark);
            self.chrome
                .appearance
                .set_checked(tree, ToggleKind::Switch, self.dark)
                .map_err(app_error)?;
        }
        self.motion_policy(tree)
            .and_then(|()| self.sync(tree))
            .map_err(app_error)
    }
    fn before_paint(
        &mut self,
        tree: &mut UiTree,
        _: Size,
        _: bool,
        timing: FrameTiming,
    ) -> std::result::Result<(), Error> {
        if tree.frame_policy().is_continuous() {
            let now = timing.predicted_presentation_timestamp;
            if let Some(prev) = self.previous_frame.replace(now) {
                let mut c = self.camera.get();
                c.yaw += now.saturating_sub(prev).as_secs_f32().min(0.1) * 0.45;
                self.camera.set(c);
            }
            if now.saturating_sub(self.telemetry_at) >= Duration::from_secs(1) {
                self.sync(tree).map_err(app_error)?;
                self.telemetry_at = now;
            }
        }
        Ok(())
    }
    fn frame_submitted(&mut self, _: &UiTree, _: FrameSubmission) {
        self.submissions += 1;
    }
}
