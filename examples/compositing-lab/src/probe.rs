//! Observe painted placements and successful submissions from the same managed window used interactively.

use crate::{
    Result,
    app::{Lab, Mode, SIZE},
    app_error,
    minerals::Camera,
};
use oxiview::{
    AppContext, AppWindow, FramePolicy, ManagedWindow, Rect, WindowAttributes,
    desktop::{PhysicalSize, PlatformCommand, SystemPreferences, WindowEvent, WindowWaker},
    window::{Application, Error, FrameSubmission, FrameTiming, PaintedScene, Scheduler},
};
use std::{
    sync::mpsc::{self, Receiver, Sender},
    time::Duration,
};

pub(crate) struct State {
    pub mode: Option<Mode>,
    pub policy: FramePolicy,
    pub dark: bool,
    pub reduced: bool,
    pub motion: bool,
    pub camera: Camera,
    pub frames: u64,
    pub submissions: u64,
    pub layout_passes: u64,
    pub survey: Survey,
    pub transport: Transport,
}
pub(crate) struct Survey {
    pub speed: u8,
    pub overhead: bool,
    pub presentations: u64,
}
pub(crate) struct Transport {
    pub playing: bool,
    pub position: Duration,
    pub muted: bool,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Placement {
    pub underlay: bool,
    pub backdrop_blur: bool,
    pub video: Option<(Rect, Rect)>,
    pub focused: bool,
}
pub(crate) struct Sample {
    pub state: State,
    pub placement: Placement,
}
struct Request {
    events: Vec<WindowEvent>,
    reply: Sender<Sample>,
}
pub(crate) struct Port {
    pub context: AppContext,
    requests: Sender<Request>,
}
impl Port {
    pub(crate) fn inspect(&self) -> Result<Sample> {
        self.deliver(Vec::new())
    }
    pub(crate) fn deliver(&self, events: Vec<WindowEvent>) -> Result<Sample> {
        let (reply, rx) = mpsc::channel();
        self.requests
            .send(Request { events, reply })
            .map_err(|_| "lab window closed")?;
        self.context.waker().wake()?;
        Ok(rx.recv_timeout(Duration::from_secs(8))?)
    }
}

pub(crate) fn attributes() -> WindowAttributes {
    WindowAttributes {
        title: "Compositing Lab".into(),
        logical_size: SIZE,
        resize_timeout: Duration::from_secs(2),
    }
}

pub(crate) fn observed_window() -> (AppWindow, Receiver<Port>) {
    let (ready, port) = mpsc::channel();
    let window = AppWindow::try_new(attributes(), move |context| {
        let managed = Lab::window(context.clone()).map_err(app_error)?;
        let (requests, rx) = mpsc::channel();
        ready.send(Port { context, requests }).map_err(app_error)?;
        Ok(Observed {
            managed,
            requests: rx,
            painted: Default::default(),
            submitted: Default::default(),
        })
    })
    .with_display_sync();
    (window, port)
}
struct Observed {
    managed: ManagedWindow<Lab>,
    requests: Receiver<Request>,
    painted: Placement,
    submitted: Placement,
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
        if matches!(event, WindowEvent::Wake) {
            for request in self.requests.try_iter() {
                for event in request.events {
                    self.managed.event(&event, scheduler, waker)?;
                }
                let state = self.managed.host().observe(self.managed.tree());
                let _ = request.reply.send(Sample {
                    state,
                    placement: self.submitted,
                });
            }
        }
        Ok(())
    }
    fn paint(
        &mut self,
        t: FrameTiming,
        size: PhysicalSize,
        scale: f64,
    ) -> std::result::Result<PaintedScene, Error> {
        let scene = self.managed.paint(t, size, scale)?;
        self.painted = Placement {
            backdrop_blur: scene.underlay.is_some()
                && scene
                    .scene
                    .encode(scene.root)
                    .map_err(app_error)?
                    .has_blurs(),
            underlay: scene
                .underlay
                .as_ref()
                .is_some_and(|u| u.fallback.is_some()),
            video: scene
                .native_views
                .placements
                .first()
                .map(|v| (v.frame, v.clip)),
            focused: scene.native_views.focused.is_some(),
        };
        Ok(scene)
    }
    fn flush_platform(&mut self, cmd: &mut Vec<PlatformCommand>) -> std::result::Result<(), Error> {
        self.managed.flush_platform(cmd)
    }
    fn frame_submitted(&mut self, f: FrameSubmission) {
        self.submitted = self.painted;
        self.managed.frame_submitted(f);
    }
}

pub(crate) fn require(ok: bool, why: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(why.to_owned().into())
    }
}
