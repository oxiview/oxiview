//! Opt-in exercise of the native Workbench and its GPU presenter.

use crate::{
    Result,
    app::{Project, ThreadMode, Workspace, app_error},
};
use oxiview::{
    AppContext,
    desktop::{WindowId, WindowWaker},
    window::{Error, FrameKind, FrameSubmission},
};
use oxiview_app::run_macos_multi_window;
use oxiview_platform_macos::{MacOsControl, MacOsPlatform};
use std::{
    collections::BTreeMap,
    fmt,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, ThreadId},
    time::{Duration, Instant},
};

const EXERCISE_LIMIT: Duration = Duration::from_secs(8);
const PROCESS_LIMIT: Duration = Duration::from_secs(9);
const PRESENTATION_POLL: Duration = Duration::from_millis(16);

#[derive(Clone)]
pub(super) struct Session(Sender<Observation>);

pub(super) enum Command {
    Open,
    Repaint,
    Close,
}

struct Port {
    waker: WindowWaker,
    commands: Sender<Command>,
}

enum Event {
    Ready {
        id: WindowId,
        port: Port,
    },
    Submitted {
        kind: FrameKind,
        submitted_at: Duration,
        wake_repaint: bool,
    },
    Destroyed {
        accepted_close: bool,
    },
}

struct Observation {
    project: Project,
    thread: ThreadId,
    event: Event,
}

pub(super) struct Observer {
    session: Session,
    project: Project,
    commands: Receiver<Command>,
    repaint_pending: bool,
    accepted_close: bool,
}

impl Session {
    pub(super) fn observe(
        &self,
        context: &AppContext,
        project: Project,
    ) -> std::result::Result<Observer, Error> {
        if !context.capabilities().native_surface {
            return Err(app_error("Native smoke requires a native surface"));
        }
        let (commands, receive) = mpsc::channel();
        let observer = Observer {
            session: self.clone(),
            project,
            commands: receive,
            repaint_pending: false,
            accepted_close: false,
        };
        observer.send(Event::Ready {
            id: context.window_id(),
            port: Port {
                waker: context.waker(),
                commands,
            },
        })?;
        Ok(observer)
    }
}

impl Observer {
    fn send(&self, event: Event) -> std::result::Result<(), Error> {
        self.session
            .0
            .send(Observation {
                project: self.project,
                thread: thread::current().id(),
                event,
            })
            .map_err(app_error)
    }

    pub(super) fn wake(&mut self) -> Option<Command> {
        let command = self.commands.try_recv().ok()?;
        match command {
            Command::Open => {}
            Command::Repaint => self.repaint_pending = true,
            Command::Close => self.accepted_close = true,
        }
        Some(command)
    }

    pub(super) fn frame_submitted(&mut self, frame: FrameSubmission) {
        let kind = frame.timing.kind;
        let wake_repaint = kind == FrameKind::Vsync && std::mem::take(&mut self.repaint_pending);
        let _ = self.send(Event::Submitted {
            kind,
            submitted_at: frame.submission_timestamp,
            wake_repaint,
        });
    }

    pub(super) fn destroyed(&self) {
        let _ = self.send(Event::Destroyed {
            accepted_close: self.accepted_close,
        });
    }
}

#[expect(
    clippy::print_stderr,
    clippy::print_stdout,
    reason = "this command reports its results and errors to the terminal"
)]
pub(super) fn run(mode: ThreadMode) -> Result<()> {
    let started = Instant::now();
    let platform = MacOsPlatform::default().with_presentation_diagnostics();
    let control = platform.control();
    let (send, observations) = mpsc::channel();
    let (finished, wait) = mpsc::channel::<()>();
    let watchdog = thread::Builder::new()
        .name("workbench-native-watchdog".into())
        .spawn(move || {
            if wait.recv_timeout(PROCESS_LIMIT.saturating_sub(started.elapsed()))
                == Err(RecvTimeoutError::Timeout)
            {
                eprintln!("{mode} native smoke exceeded {PROCESS_LIMIT:?}");
                std::process::exit(1);
            }
        })?;
    let main = thread::current().id();
    let driver = thread::Builder::new()
        .name("workbench-native-smoke".into())
        .spawn(move || {
            let mut probe = Probe {
                mode,
                main,
                control,
                observations,
                deadline: started + EXERCISE_LIMIT,
                windows: BTreeMap::new(),
            };
            let result = probe.exercise();
            if let Err(error) = &result {
                eprintln!("{mode} native smoke failed: {error}");
                for window in probe.windows.values() {
                    eprintln!("  {window}");
                }
                if let Err(error) = probe.control.request_exit() {
                    eprintln!("Native cleanup failed: {error}");
                }
            }
            result
        })?;

    let windows = Workspace::new(mode, None)
        .with_native_smoke(Session(send))
        .windows();
    let native_result = run_macos_multi_window(platform, windows);
    let observed = driver.join().map_err(|_| "Native smoke driver panicked")?;
    let _ = finished.send(());
    watchdog
        .join()
        .map_err(|_| "Native smoke watchdog panicked")?;
    native_result?;
    let windows = observed?;
    println!(
        "{mode} native smoke passed in {:.2?} (AppKit {main:?})",
        started.elapsed()
    );
    for window in windows.values() {
        println!("  {window}");
    }
    Ok(())
}

struct Window {
    project: Project,
    id: WindowId,
    thread: ThreadId,
    port: Port,
    resize_submissions: u64,
    vsync_submissions: u64,
    first_vsync_submission: Option<Duration>,
    presentations: u64,
    undisplayed: u64,
    last_presentation: f64,
    repaint_submission: Option<Duration>,
    key_exposed: bool,
    destroyed: bool,
}

impl fmt::Display for Window {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} ({:?}, {:?}) resize_submissions={} vsync_submissions={} \
             observed_positive_metal_presentations={} observed_zero_metal_callbacks={} \
             wake_repaint_submissions={} key_exposed={} destroyed={}",
            self.project.name(),
            self.id,
            self.thread,
            self.resize_submissions,
            self.vsync_submissions,
            self.presentations,
            self.undisplayed,
            usize::from(self.repaint_submission.is_some()),
            self.key_exposed,
            self.destroyed,
        )
    }
}

impl Window {
    fn presented(&self) -> bool {
        self.presented_since(Duration::ZERO)
    }

    fn presented_since(&self, earliest: Duration) -> bool {
        displayed_ordinary_frame(
            self.first_vsync_submission,
            self.last_presentation,
            earliest,
        )
    }

    fn send(&self, command: Command) -> Result<()> {
        self.port
            .commands
            .send(command)
            .map_err(|_| "Workbench command channel closed")?;
        self.port.waker.wake()?;
        Ok(())
    }
}

fn displayed_ordinary_frame(
    submitted: Option<Duration>,
    presented: f64,
    earliest: Duration,
) -> bool {
    presented.is_finite()
        && presented > 0.0
        && submitted.is_some_and(|submitted| presented >= earliest.max(submitted).as_secs_f64())
}

struct Probe {
    mode: ThreadMode,
    main: ThreadId,
    control: MacOsControl,
    observations: Receiver<Observation>,
    deadline: Instant,
    windows: BTreeMap<u64, Window>,
}

impl Probe {
    #[expect(
        clippy::print_stderr,
        reason = "this command reports its results and errors to the terminal"
    )]
    fn exercise(&mut self) -> Result<BTreeMap<u64, Window>> {
        self.wait_for(
            "front Harbor Notes to submit an ordinary frame and display",
            |windows| {
                windows.contains_key(&1)
                    && windows
                        .get(&2)
                        .is_some_and(|harbor| harbor.key_exposed && harbor.presented())
            },
        )?;
        let cedar = self.window(1)?;
        let already_presented = cedar.presented();
        let (ordered_at, was_exposed) = self
            .control
            .diagnostic_order_front(cedar.id, self.deadline)?;
        let earliest = if already_presented || was_exposed {
            Duration::ZERO
        } else {
            ordered_at
        };
        self.wait_for(
            "Cedar Atlas to become key and display an ordinary frame",
            |windows| {
                windows
                    .get(&1)
                    .is_some_and(|cedar| cedar.key_exposed && cedar.presented_since(earliest))
            },
        )?;
        eprintln!(
            "Harbor Notes displayed as the initial key window. Cedar Atlas became key after ordering and independently displayed an ordinary frame"
        );
        self.window(1)?.send(Command::Open)?;
        self.wait_for(
            "the project opened by Cedar Atlas to submit an ordinary frame and display",
            |windows| windows.get(&3).is_some_and(Window::presented),
        )?;
        eprintln!("Cedar Atlas opened a third project that submitted and displayed");

        self.close(2)?;
        let survivor = self.window(3)?;
        let previous_presentations = survivor.presentations;
        survivor.send(Command::Repaint)?;
        self.wait_for(
            "the surviving project to repaint and display after its wake",
            |windows| {
                windows.get(&3).is_some_and(|window| {
                    window.presentations > previous_presentations
                        && window.repaint_submission.is_some_and(|submitted| {
                            window.last_presentation >= submitted.as_secs_f64()
                        })
                })
            },
        )?;
        eprintln!(
            "Third project submitted a repaint after wake and Metal reported a later presentation"
        );
        self.close(3)?;
        self.close(1)?;
        Ok(std::mem::take(&mut self.windows))
    }

    #[expect(
        clippy::print_stderr,
        reason = "this command reports its results and errors to the terminal"
    )]
    fn close(&mut self, project: u64) -> Result<()> {
        self.window(project)?.send(Command::Close)?;
        self.wait_for(
            &format!("{} to close", Project(project).name()),
            |windows| windows.get(&project).is_some_and(|window| window.destroyed),
        )?;
        eprintln!(
            "{} destroyed after Workbench issued Close",
            Project(project).name()
        );
        Ok(())
    }

    fn window(&self, project: u64) -> Result<&Window> {
        self.windows
            .get(&project)
            .ok_or_else(|| format!("Missing {}", Project(project).name()).into())
    }

    fn wait_for(
        &mut self,
        description: &str,
        ready: impl Fn(&BTreeMap<u64, Window>) -> bool,
    ) -> Result<()> {
        loop {
            let remaining = self.deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(format!("Timed out waiting for {description}").into());
            }
            for window in self.windows.values_mut() {
                window.key_exposed = self.control.diagnostic_key_window_exposed(window.id)?;
                let records = self
                    .control
                    .diagnostic_presented_drawables_for_window(window.id)?;
                for (_, time) in records {
                    if time.is_finite() && time > 0.0 {
                        window.presentations += 1;
                        window.last_presentation = window.last_presentation.max(time);
                    } else if time == 0.0 {
                        window.undisplayed += 1;
                    }
                }
            }
            if ready(&self.windows) {
                return Ok(());
            }
            match self
                .observations
                .recv_timeout(remaining.min(PRESENTATION_POLL))
            {
                Ok(observation) => self.observe(observation)?,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(format!("Workbench stopped while waiting for {description}").into());
                }
            }
        }
    }

    fn observe(&mut self, observation: Observation) -> Result<()> {
        let Observation {
            project,
            thread,
            event,
        } = observation;
        if let Event::Ready { id, port } = event {
            if !matches!(project.0, 1..=3)
                || self.windows.contains_key(&project.0)
                || self.windows.values().any(|window| window.id == id)
            {
                return Err(format!("Unexpected window {} ({id:?})", project.name()).into());
            }
            let shared = matches!(self.mode, ThreadMode::Shared);
            if thread == self.main
                || self
                    .windows
                    .values()
                    .any(|w| (w.thread == thread) != shared)
            {
                return Err(format!(
                    "Unexpected {} thread {thread:?} in {} mode",
                    project.name(),
                    self.mode
                )
                .into());
            }
            self.windows.insert(
                project.0,
                Window {
                    project,
                    id,
                    thread,
                    port,
                    resize_submissions: 0,
                    vsync_submissions: 0,
                    first_vsync_submission: None,
                    presentations: 0,
                    undisplayed: 0,
                    last_presentation: 0.0,
                    repaint_submission: None,
                    key_exposed: false,
                    destroyed: false,
                },
            );
            return Ok(());
        }

        let window = self
            .windows
            .get_mut(&project.0)
            .ok_or("Observation before window initialization")?;
        if window.thread != thread || window.destroyed {
            return Err(format!(
                "Unexpected observation from {} on {thread:?}",
                project.name()
            )
            .into());
        }
        match event {
            Event::Submitted {
                kind,
                submitted_at,
                wake_repaint,
            } => {
                match kind {
                    FrameKind::Resize => window.resize_submissions += 1,
                    FrameKind::Vsync => {
                        window.vsync_submissions += 1;
                        window.first_vsync_submission.get_or_insert(submitted_at);
                    }
                }
                if wake_repaint {
                    window.repaint_submission = Some(submitted_at);
                }
            }
            Event::Destroyed { accepted_close } => {
                if !accepted_close {
                    return Err(
                        format!("{} closed outside the smoke scenario", project.name()).into(),
                    );
                }
                window.destroyed = true;
            }
            Event::Ready { .. } => return Err("Window initialized twice".into()),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occluded_startup_requires_an_ordinary_submission_and_positive_post_order_display() {
        let ordered = Duration::from_secs(2);
        let submitted = Some(Duration::from_millis(2100));
        assert!(!displayed_ordinary_frame(None, 2.2, ordered));
        assert!(!displayed_ordinary_frame(submitted, 0.0, ordered));
        assert!(!displayed_ordinary_frame(submitted, 2.05, ordered));
        assert!(!displayed_ordinary_frame(
            Some(Duration::from_secs(1)),
            1.5,
            ordered
        ));
        assert!(displayed_ordinary_frame(submitted, 2.2, ordered));
    }
}
