use crate::{
    Result,
    app::Lab,
    app::{DemoSample, Handoff},
    app_error,
    view::{self, Stage},
};
use oxiview_app::{AppContext, AppWindow};
use oxiview_platform::WindowEvent;
use oxiview_style::motion::MotionSample;
use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
    time::Duration,
};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MotionPolicy {
    pub reduced: bool,
    pub system_reduced: bool,
    pub explicit: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Observation {
    pub stage: Stage,
    pub puck: MotionSample,
    pub target: f64,
    pub demos: DemoSample,
    pub dragging: bool,
    pub policy: MotionPolicy,
    pub active: bool,
    pub style_active: bool,
    pub retarget: Option<Handoff>,
    pub release: Option<Handoff>,
    pub reduced_active: u64,
    pub refusals: u64,
    pub frames: u64,
    pub submissions: u64,
    pub interval: Duration,
}

impl Observation {
    pub(crate) fn new(stage: Stage, puck: MotionSample, demos: DemoSample) -> Self {
        Self {
            stage,
            puck,
            target: puck.value,
            demos,
            dragging: false,
            policy: MotionPolicy::default(),
            active: false,
            style_active: false,
            retarget: None,
            release: None,
            reduced_active: 0,
            refusals: 0,
            frames: 0,
            submissions: 0,
            interval: Duration::ZERO,
        }
    }
}

pub(crate) struct Request {
    pub events: Vec<WindowEvent>,
    pub reply: Sender<Observation>,
}

pub(crate) struct Port {
    pub context: AppContext,
    requests: Sender<Request>,
}

impl Port {
    pub(crate) fn inspect(&self) -> Result<Observation> {
        self.deliver(Vec::new())
    }

    // Native smoke uses window-local events sent through the app's wake handle.
    // Headless uses the backend Driver for input and a wake as a FIFO fence.
    pub(crate) fn deliver(&self, events: Vec<WindowEvent>) -> Result<Observation> {
        let (reply, result) = mpsc::channel();
        self.requests
            .send(Request { events, reply })
            .map_err(|_| "Motion Lab event channel closed")?;
        self.context.waker().wake()?;
        Ok(result.recv_timeout(Duration::from_secs(2))?)
    }
}

pub(crate) fn window() -> (AppWindow, Receiver<Port>) {
    let (ready, port) = mpsc::channel();
    let window = AppWindow::try_new(view::attributes(), move |context| {
        let (requests, events) = mpsc::channel();
        let lab = Lab::new(Some(events))?;
        ready.send(Port { context, requests }).map_err(app_error)?;
        Ok(lab)
    });
    (window, port)
}

pub(crate) fn require(condition: bool, failure: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(failure.into())
    }
}

pub(crate) fn check_handoff(handoff: Option<Handoff>, label: &str) -> Result<Handoff> {
    let handoff = handoff.ok_or_else(|| format!("{label} did not occur"))?;
    require(
        handoff.before.active
            && handoff.after.active
            && handoff.before.velocity.abs() > 1.
            && (handoff.before.value - handoff.after.value).abs() < 1e-8
            && (handoff.before.velocity - handoff.after.velocity).abs() < 1e-8,
        &format!("{label} must preserve position and nonzero velocity: {handoff:?}"),
    )?;
    Ok(handoff)
}

pub(crate) const IDLE_OPPORTUNITIES: u32 = 120;

pub(crate) struct Watchdog {
    stop: Option<Sender<()>>,
    worker: Option<JoinHandle<()>>,
}

impl Watchdog {
    #[expect(
        clippy::print_stderr,
        reason = "this command reports its results and errors to the terminal"
    )]
    pub(crate) fn start(label: &'static str, limit: Duration) -> Result<Self> {
        let (stop, wait) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("motion-lab-watchdog".into())
            .spawn(move || {
                if wait.recv_timeout(limit) == Err(RecvTimeoutError::Timeout) {
                    eprintln!("{label} exceeded {limit:?}");
                    std::process::exit(1);
                }
            })?;
        Ok(Self {
            stop: Some(stop),
            worker: Some(worker),
        })
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
