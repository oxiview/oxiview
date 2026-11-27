//! Drives the hosted workbench through the headless composition root.

mod scenario;

use crate::{
    Result,
    app::{Attachment, Project, ProjectState, ThreadMode, Workspace, app_error},
    view::WorkbenchView,
};
use oxiview::{
    AppContext, Point, UiTree,
    desktop::{Error as PlatformError, EventLoopDispatcher, WindowChrome, WindowId, WindowWaker},
    headless::{
        HeadlessControl as Driver, HeadlessOutput, HeadlessPlatform, run_headless_multi_window,
    },
    window::{Error, FrameKind, FrameSubmission, RgbaImage},
};
use std::{
    fmt,
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, ThreadId},
    time::{Duration, Instant},
};

const REFRESH: Duration = Duration::from_millis(16);
const HANDSHAKE: Duration = Duration::from_secs(5);
const RUN_TIMEOUT: Duration = if cfg!(debug_assertions) {
    // Unoptimized CPU rendering takes longer across the transition frames.
    Duration::from_secs(40)
} else {
    Duration::from_secs(20)
};

pub(super) struct WindowReady {
    project: Project,
    id: WindowId,
    waker: WindowWaker,
    output: HeadlessOutput,
    thread: ThreadId,
    observations: Receiver<Observation>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Submissions {
    resize: u64,
    vsync: u64,
}

#[derive(Debug, PartialEq)]
struct Snapshot {
    folder: Option<PathBuf>,
    attachments: Vec<Attachment>,
    pasted_text: Option<String>,
    dropped_text: Option<String>,
    pasted_png: Option<RgbaImage>,
    chrome: WindowChrome,
    first_file: Option<Point>,
    captured: bool,
    pending: usize,
    status: String,
    submissions: Submissions,
}

enum Observation {
    Snapshot(Box<Snapshot>, Point),
    Destroyed { canceled: usize },
}

/// The observation hook does not produce commands, input, invalidation or frames.
pub(super) struct Observer {
    observations: Sender<Observation>,
    submissions: Submissions,
}

impl Observer {
    pub(super) fn new(
        sender: &Sender<WindowReady>,
        context: &AppContext,
        project: Project,
    ) -> std::result::Result<Self, Error> {
        let (observations, receive) = mpsc::channel();
        sender
            .send(WindowReady {
                project,
                id: context.window_id(),
                waker: context.waker(),
                output: context
                    .headless_output()
                    .ok_or_else(|| app_error("Missing headless presenter"))?,
                thread: thread::current().id(),
                observations: receive,
            })
            .map_err(app_error)?;
        Ok(Self {
            observations,
            submissions: Submissions::default(),
        })
    }

    pub(super) fn snapshot(
        &self,
        state: &ProjectState,
        pending: usize,
        view: &WorkbenchView,
        tree: &UiTree,
    ) -> std::result::Result<(), Error> {
        let snapshot = Snapshot {
            folder: state.folder.clone(),
            attachments: state.attachments.clone(),
            pasted_text: state.pasted_text.clone(),
            dropped_text: state.dropped_text.clone(),
            pasted_png: state
                .pasted_png
                .as_ref()
                .map(|preview| preview.image.clone()),
            chrome: state.chrome,
            first_file: view.first_file_center(tree)?,
            captured: tree.capture_holder().is_some(),
            pending,
            status: state.status.clone(),
            submissions: self.submissions,
        };
        let _ = self.observations.send(Observation::Snapshot(
            Box::new(snapshot),
            view.attach_button_center(tree)?,
        ));
        Ok(())
    }

    pub(super) fn frame_submitted(&mut self, frame: FrameSubmission) {
        match frame.timing.kind {
            FrameKind::Resize => self.submissions.resize += 1,
            FrameKind::Vsync => self.submissions.vsync += 1,
        }
    }

    pub(super) fn destroyed(&self, canceled: usize) {
        let _ = self.observations.send(Observation::Destroyed { canceled });
    }
}

struct Ready {
    driver: Driver,
    dispatcher: EventLoopDispatcher,
    initial: Vec<WindowId>,
}

pub(super) struct Report {
    mode: ThreadMode,
    totals: Marks,
    idle: Marks,
    idle_opportunities: usize,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "{} replay passed — panels, clipboard, incoming drops, outbound drag success and cancellation, window appearance and lifecycle",
            self.mode
        )?;
        writeln!(
            f,
            "  resize_submissions={} vsync_submissions={} presentations={} frame_events={}",
            self.totals.submissions.resize,
            self.totals.submissions.vsync,
            self.totals.presents,
            self.totals.counters.frames
        )?;
        write!(
            f,
            "  idle_opportunities={} idle_frame_events={} idle_submissions={} idle_presentations={}",
            self.idle_opportunities,
            self.idle.counters.frames,
            self.idle.submissions.vsync + self.idle.submissions.resize,
            self.idle.presents
        )
    }
}

pub(super) fn run(mode: ThreadMode) -> Result<Report> {
    let (result, completed) = mpsc::channel();
    // Supervise the driver as well as the runner. A broken platform that stalls
    // inside a port call must still let the headless executable fail and exit.
    thread::Builder::new()
        .name(format!("workbench-{mode}-replay"))
        .spawn(move || {
            let _ = result.send(run_inner(mode));
        })?;
    completed
        .recv_timeout(RUN_TIMEOUT)
        .map_err(|err| format!("{mode} replay did not finish: {err}"))?
}

fn run_inner(mode: ThreadMode) -> Result<Report> {
    let (window, windows) = mpsc::channel();
    let (ready, startup) = mpsc::channel();
    let (ended, done) = mpsc::channel();
    thread::Builder::new()
        .name("workbench-headless-main".into())
        .spawn(move || {
            let _ = ended.send(compose(mode, window, ready));
        })?;
    let ready = startup
        .recv_timeout(HANDSHAKE)
        .map_err(|err| format!("Composition startup: {err}"))?;
    let report = scenario::exercise(mode, &ready, &windows);
    if report.is_err() {
        let _ = ready.dispatcher.dispatch(|context| {
            let _ = context.request_exit();
        });
    }
    let finished = done
        .recv_timeout(HANDSHAKE)
        .map_err(|err| format!("Composition shutdown: {err}"));
    match (report, finished) {
        (Ok(report), Ok(Ok(()))) => Ok(report),
        (Ok(_), Ok(Err(error))) => Err(error),
        (Ok(_), Err(error)) => Err(error.into()),
        (Err(error), Ok(Ok(()))) => Err(error),
        (Err(error), Ok(Err(shutdown))) => {
            Err(format!("{error}. Composition reported {shutdown}").into())
        }
        (Err(error), Err(shutdown)) => Err(format!("{error}. {shutdown}").into()),
    }
}

fn compose(mode: ThreadMode, windows: Sender<WindowReady>, ready: Sender<Ready>) -> Result<()> {
    let (platform, driver) = HeadlessPlatform::new(REFRESH)?;
    run_headless_multi_window(
        platform,
        Workspace::new(mode, Some(windows)).windows(),
        move |context, outputs| {
            let capabilities = context.capabilities();
            let desktop = capabilities.desktop;
            if capabilities.native_surface
                || ![
                    desktop.menus,
                    desktop.rich_clipboard,
                    desktop.open_folders,
                    desktop.open_multiple_files,
                    desktop.file_drop,
                    desktop.text_drop,
                    desktop.drag_source,
                    desktop.extended_title_bar,
                    desktop.window_material,
                ]
                .into_iter()
                .all(|supported| supported)
            {
                return Err(PlatformError::OperationFailed(
                    "Unexpected headless desktop capabilities".into(),
                ));
            }
            ready
                .send(Ready {
                    driver,
                    dispatcher: context.dispatcher()?,
                    initial: outputs.iter().map(|(id, _)| *id).collect(),
                })
                .map_err(|err| PlatformError::OperationFailed(err.to_string()))
        },
    )?;
    Ok(())
}

impl WindowReady {
    fn fence(&self) -> Result<(Snapshot, Point)> {
        self.waker.wake()?;
        let observed = self
            .observations
            .recv_timeout(HANDSHAKE)
            .map_err(|err| format!("{} input handshake: {err}", self.project.name()))?;
        match observed {
            Observation::Snapshot(snapshot, attach) => Ok((*snapshot, attach)),
            Observation::Destroyed { .. } => {
                Err(format!("{} closed unexpectedly", self.project.name()).into())
            }
        }
    }

    fn settled(&self) -> Result<Snapshot> {
        // The first Wake follows the initiating input. The backend may enqueue
        // the reply behind it. The second Wake follows that reply as well.
        self.fence()?;
        Ok(self.fence()?.0)
    }

    fn ready(&self, driver: &Driver) -> Result<()> {
        let deadline = Instant::now() + HANDSHAKE;
        while driver.counters(self.id)?.resize_acknowledgements == 0 {
            require(
                Instant::now() < deadline,
                "Initial resize was not acknowledged",
            )?;
            thread::sleep(Duration::from_millis(1));
        }
        let state = self.settled()?;
        require(
            state.pending == 0 && state.status == "Ready",
            "Desktop setup did not complete",
        )?;
        let marks = self.marks(driver)?;
        require(
            marks.resize_only(),
            "Initial resize counters are inconsistent",
        )?;
        let image = self
            .output
            .snapshot()?
            .image
            .ok_or("Missing initial workbench image")?;
        let size = self.project.window_size();
        require(
            f64::from(image.width()) == size.width() && f64::from(image.height()) == size.height(),
            "Unexpected initial workbench image size",
        )?;
        Ok(())
    }

    fn close(&self, driver: &Driver, pending: usize) -> Result<()> {
        driver.request_user_close(self.id)?;
        match self
            .observations
            .recv_timeout(HANDSHAKE)
            .map_err(|err| format!("{} close handshake: {err}", self.project.name()))?
        {
            Observation::Destroyed { canceled } if canceled == pending => Ok(()),
            _ => Err(format!(
                "{} did not retire {pending} request(s) on close",
                self.project.name()
            )
            .into()),
        }
    }

    fn marks(&self, driver: &Driver) -> Result<Marks> {
        let (snapshot, _) = self.fence()?;
        Ok(Marks {
            counters: observed_counters(driver, self.id)?,
            submissions: snapshot.submissions,
            presents: self.output.snapshot()?.presents,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counters {
    frames: u64,
    resize_acknowledgements: u64,
    resize_timeouts: u64,
}

fn observed_counters(driver: &Driver, id: WindowId) -> Result<Counters> {
    let counters = driver.counters(id)?;
    Ok(Counters {
        frames: counters.frames,
        resize_acknowledgements: counters.resize_acknowledgements,
        resize_timeouts: counters.resize_timeouts,
    })
}

fn invalid_driver(error: impl fmt::Display) -> bool {
    error.to_string().starts_with("invalid headless operation")
}

fn destroyed_driver(error: impl fmt::Display) -> bool {
    error.to_string() == "window has been destroyed"
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Marks {
    counters: Counters,
    submissions: Submissions,
    presents: u64,
}

impl Marks {
    fn resize_only(self) -> bool {
        self.counters
            == (Counters {
                resize_acknowledgements: 1,
                ..Counters::default()
            })
            && self.submissions
                == (Submissions {
                    resize: 1,
                    vsync: 0,
                })
            && self.presents == 1
    }

    fn add(&mut self, other: Self) {
        self.counters.frames += other.counters.frames;
        self.counters.resize_acknowledgements += other.counters.resize_acknowledgements;
        self.counters.resize_timeouts += other.counters.resize_timeouts;
        self.submissions.resize += other.submissions.resize;
        self.submissions.vsync += other.submissions.vsync;
        self.presents += other.presents;
    }
}

fn require(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(message.to_owned().into())
    }
}
