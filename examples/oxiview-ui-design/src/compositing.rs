//! Window-thread ownership of the currently mounted external surface and its display clock.
mod pages;
pub(crate) mod snippets;

use crate::{
    Result,
    app::Studio,
    catalog::Showcase,
    game::Game,
    i18n::Locale,
    minerals::Camera,
    ui::{Ui, err},
    video::Video,
};
use oxiview::{
    AppContext, FramePolicy, LayerId, NodeId, Size, UiTree,
    style::motion::{MotionSpec, Spring},
};
use std::{cell::Cell, rc::Rc, time::Duration};

pub(crate) struct Scenes {
    context: Option<AppContext>,
    active: Option<Session>,
}
struct Session {
    surface: Surface,
    locale: Locale,
    action: Rc<Cell<Option<Action>>>,
    readout: Rc<Cell<Option<NodeId>>>,
    next_sample: Option<Duration>,
    sampled_policy: Option<FramePolicy>,
    first_layout: Option<u64>,
    frames: u64,
    submissions: u64,
}
enum Surface {
    Orbit(Orbit),
    Survey(Survey),
    Player(Video),
}
struct Survey {
    game: Game,
    score: u32,
    arena: Rc<Cell<Option<NodeId>>>,
    extent: Size,
}
struct Orbit {
    camera: Rc<Cell<Camera>>,
    layer: LayerId,
    requested: FramePolicy,
    previous: Option<Duration>,
    drawer: Rc<Cell<Option<NodeId>>>,
    open: bool,
}
#[derive(Clone, Copy)]
enum Action {
    Rotate,
    Orbit,
    Tilt,
    Inspector,
    Policy(FramePolicy),
    Speed,
    Camera,
    Play,
    Seek(Duration),
    Mute,
}

pub(crate) fn page(s: &Studio, page: Showcase, l: Locale) -> Ui {
    let mut scenes = s.external.borrow_mut();
    let ctx = scenes
        .context
        .as_ref()
        .filter(|c| c.capabilities().native_surface);
    let native = ctx.is_some();
    let surface = match page {
        Showcase::Viewport | Showcase::Policies => {
            let layer = LayerId::allocate();
            Surface::Orbit(Orbit {
                camera: Rc::default(),
                layer,
                requested: FramePolicy::ContinuousLayer(layer),
                previous: None,
                drawer: Rc::default(),
                open: true,
            })
        }
        Showcase::Game => Surface::Survey(Survey {
            game: Game::start(ctx, s.reduced_motion.get()).map_err(err)?,
            score: 0,
            arena: Rc::default(),
            extent: Size::default(),
        }),
        Showcase::Video => {
            Surface::Player(Video::open(native && cfg!(target_os = "macos")).map_err(err)?)
        }
    };
    let session = Session {
        surface,
        locale: l,
        action: Rc::default(),
        readout: Rc::default(),
        sampled_policy: None,
        next_sample: None,
        first_layout: None,
        frames: 0,
        submissions: 0,
    };
    let view = pages::document(s, page, &session, native)?;
    scenes.active = Some(session);
    Ok(view)
}

impl Scenes {
    pub(crate) fn new(context: Option<AppContext>) -> Self {
        Self {
            context,
            active: None,
        }
    }
    pub(crate) fn leave(&mut self) -> Result<()> {
        match self.active.take().map(|session| session.surface) {
            Some(Surface::Survey(s)) => s.game.stop(),
            Some(Surface::Player(mut player)) => player.play(false),
            _ => Ok(()),
        }
    }
    pub(crate) fn sync(
        &mut self,
        tree: &mut UiTree,
        now: Duration,
        frame: bool,
    ) -> Result<Option<Duration>> {
        let Some(session) = &mut self.active else {
            tree.set_frame_policy(FramePolicy::OnDemand);
            return Ok(None);
        };
        let action = session.action.take();
        let mut refresh = action.is_some();
        let policy = match &mut session.surface {
            Surface::Orbit(orbit) => {
                orbit.apply(tree, action)?;
                if tree.reduced_motion() {
                    FramePolicy::OnDemand
                } else {
                    orbit.requested
                }
            }
            Surface::Survey(Survey { game, score, .. }) => {
                let reduced = tree.reduced_motion();
                if action.is_some() || game.flight.reduced != reduced {
                    match action {
                        Some(Action::Speed) => game.flight.speed = game.flight.speed % 3 + 1,
                        Some(Action::Camera) => game.flight.overhead = !game.flight.overhead,
                        _ => {}
                    }
                    *score += u32::from(action.is_some()) * 10;
                    game.flight.reduced = reduced;
                    game.update()?;
                    refresh = true;
                }
                FramePolicy::OnDemand
            }
            Surface::Player(video) => {
                video.advance(now);
                match action {
                    Some(Action::Play) => video.play(!video.sample().0)?,
                    Some(Action::Seek(at)) => video.seek(at)?,
                    Some(Action::Mute) => video.mute()?,
                    _ => {}
                }
                FramePolicy::OnDemand
            }
        };
        tree.set_frame_policy(policy);
        session.frames += u64::from(frame);
        if refresh
            || session.sampled_policy != Some(policy)
            || session.next_sample.is_some_and(|at| now >= at)
        {
            session.sample(tree, policy, now, action)?;
        }
        Ok(match session.surface {
            Surface::Player(_) => session.next_sample,
            _ => None,
        })
    }
    pub(crate) fn prepare(
        &mut self,
        tree: &mut UiTree,
        viewport: Size,
        now: Duration,
    ) -> Result<()> {
        if let Some(Session {
            surface: Surface::Survey(s),
            ..
        }) = &mut self.active
            && let Some(id) = s.arena.get()
        {
            tree.layout(viewport)?;
            let extent = tree.bounds(id)?.size();
            if extent != s.extent {
                s.game.publish_preview(extent)?;
                s.extent = extent;
            }
        }
        if let Some(Session {
            surface: Surface::Orbit(orbit),
            ..
        }) = &mut self.active
        {
            if tree.frame_policy().is_continuous() {
                if let Some(previous) = orbit.previous.replace(now) {
                    let mut c = orbit.camera.get();
                    c.yaw += now.saturating_sub(previous).as_secs_f32().min(0.1) * 0.45;
                    orbit.camera.set(c);
                }
            } else {
                orbit.previous = None;
            }
        }
        Ok(())
    }
    pub(crate) fn submitted(&mut self) {
        if let Some(session) = &mut self.active {
            session.submissions += 1;
        }
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn live_snapshot(&self) -> LiveSnapshot {
        let Some(session) = &self.active else {
            return LiveSnapshot::default();
        };
        match &session.surface {
            Surface::Orbit(orbit) => LiveSnapshot {
                camera_yaw: orbit.camera.get().yaw,
                ..LiveSnapshot::default()
            },
            Surface::Survey(survey) => LiveSnapshot {
                underlay_presentations: survey.game.presentations(),
                ..LiveSnapshot::default()
            },
            Surface::Player(video) => {
                let (playing, position) = video.sample();
                LiveSnapshot {
                    native_video: video.handle.address().is_some(),
                    video_playing: playing,
                    video_position: position,
                    ..LiveSnapshot::default()
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn toggle_play(&self) {
        if let Some(session) = &self.active {
            session.action.set(Some(Action::Play));
        }
    }
}

#[cfg(target_os = "macos")]
#[derive(Clone, Copy, Default)]
pub(crate) struct LiveSnapshot {
    pub camera_yaw: f32,
    pub underlay_presentations: u64,
    pub native_video: bool,
    pub video_playing: bool,
    pub video_position: Duration,
}

impl Session {
    fn sample(
        &mut self,
        tree: &mut UiTree,
        policy: FramePolicy,
        now: Duration,
        action: Option<Action>,
    ) -> Result<()> {
        let l = self.locale;
        let layout = tree.diagnostics().layout_passes;
        let layouts = layout - *self.first_layout.get_or_insert(layout);
        let mut sample_again = policy.is_continuous();
        let text = match &self.surface {
            Surface::Orbit(o) if o.drawer.get().is_some() => {
                let c = o.camera.get();
                format!(
                    "{}   /   {} {:.0}°   /   {} {:.0}°",
                    if policy.is_continuous() {
                        l.tr("Rotating", "旋转中")
                    } else {
                        l.tr("Paused", "已暂停")
                    },
                    l.tr("Yaw", "航向"),
                    c.yaw.to_degrees().rem_euclid(360.),
                    l.tr("Pitch", "俯仰"),
                    c.pitch.to_degrees()
                )
            }
            Surface::Orbit(_) => format!(
                "{:?}   /   {} {}   /   {} {}   /   {} {}",
                policy.kind(),
                self.frames,
                l.tr("frame turns", "帧回合"),
                self.submissions,
                l.tr("UI submissions", "界面提交"),
                layouts,
                l.tr("layout passes", "布局次数")
            ),
            Surface::Survey(Survey { game: g, score, .. }) => {
                let mut reading = format!(
                    "{} {score:04}   /   {}×   /   {}",
                    l.tr("Score", "得分"),
                    g.flight.speed,
                    if g.flight.overhead {
                        l.tr("Overhead", "俯视")
                    } else {
                        l.tr("Orbit", "环绕")
                    }
                );
                let frames = g.presentations();
                if frames > 0 {
                    reading.push_str(&format!(
                        "\n{} {frames}",
                        l.tr("Surface frames at input", "输入时的底层帧数")
                    ));
                }
                reading
            }
            Surface::Player(v) => {
                let (playing, at) = v.sample();
                sample_again = playing
                    || matches!(action, Some(Action::Seek(_))) && v.handle.address().is_some();
                format!(
                    "{}   /   {:.1} s   /   {}",
                    if playing {
                        l.tr("Playing", "播放中")
                    } else {
                        l.tr("Paused", "已暂停")
                    },
                    at.as_secs_f32(),
                    if v.muted {
                        l.tr("Muted", "静音")
                    } else {
                        l.tr("Sound on", "有声")
                    }
                )
            }
        };
        if let Some(id) = self.readout.get() {
            tree.set_text(id, text)?;
        }
        self.sampled_policy = Some(policy);
        self.next_sample = sample_again.then_some(now + Duration::from_millis(500));
        Ok(())
    }
}
impl Orbit {
    fn apply(&mut self, tree: &mut UiTree, action: Option<Action>) -> Result<()> {
        let mut c = self.camera.get();
        match action {
            Some(Action::Rotate) => {
                self.requested = if self.requested.is_continuous() {
                    FramePolicy::OnDemand
                } else {
                    FramePolicy::ContinuousLayer(self.layer)
                }
            }
            Some(Action::Policy(policy)) => self.requested = policy,
            Some(Action::Orbit) => c.yaw += 0.35,
            Some(Action::Tilt) => c.pitch = if c.pitch > 0.9 { 0.2 } else { c.pitch + 0.22 },
            Some(Action::Inspector) => {
                self.open = !self.open;
                if let Some(id) = self.drawer.get() {
                    tree.transition_style(
                        id,
                        pages::drawer_style(self.open),
                        MotionSpec::Spring(Spring::default()),
                    )?;
                }
            }
            _ => return Ok(()),
        }
        self.camera.set(c);
        Ok(())
    }
}
