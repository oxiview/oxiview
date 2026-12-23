//! Window Lab exercises the public facade through the same host and .oxi
//! hierarchy in native windows and a deterministic headless replay.

mod headless;
mod smoke;
mod view;

use headless::Observation;
use oxiview::{
    AppContext, AppWindow, HostTurn, Size, UiTree, WindowAttributes, WindowHost,
    desktop::{
        ClipboardRequest, ClipboardResponse, FilePanelKind, FilePanelRequest, PlatformCommand,
        RequestId, WindowEvent,
    },
    style::Theme,
    window::{Error, FrameSubmission},
};
use std::{sync::mpsc, thread, time::Duration};
use view::{Action, Ui};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
type WindowResult<T = ()> = std::result::Result<T, Error>;

const SECOND: Duration = Duration::from_secs(1);
const USAGE: &str = if cfg!(any(windows, target_os = "macos")) {
    "Usage: window-lab [--headless | --native-smoke | --help]"
} else {
    "Usage: window-lab [--headless | --help]"
};

#[expect(
    clippy::print_stdout,
    reason = "the example reports usage and replay completion"
)]
fn main() -> Result {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next()) {
        (None, None) => oxiview::run_hosted(attributes(), |context, tree| {
            Lab::mount(context, tree, None)
        })?,
        (Some(option), None)
            if cfg!(any(windows, target_os = "macos")) && option == "--native-smoke" =>
        {
            smoke::run()?;
        }
        (Some(option), None) if option == "--headless" => {
            headless::exercise()?;
            println!("Window Lab passed headless replay.");
        }
        (Some(option), None) if option == "--help" || option == "-h" => println!("{USAGE}"),
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn attributes() -> WindowAttributes {
    WindowAttributes {
        title: "Window Lab".into(),
        logical_size: Size::new(620., 480.),
        resize_timeout: Duration::from_millis(250),
    }
}

struct Lab {
    context: AppContext,
    ui: Ui,
    commands: Vec<PlatformCommand>,
    last_request: u64,
    next_tick: Option<Duration>,
    wake_worker: mpsc::Sender<()>,
    replies: mpsc::Receiver<()>,
    observer: Option<mpsc::Sender<Observation>>,
}

impl Lab {
    fn mount(
        context: AppContext,
        tree: &mut UiTree,
        observer: Option<mpsc::Sender<Observation>>,
    ) -> WindowResult<Self> {
        tree.set_theme(Theme::from_toml(include_str!("theme.toml")).map_err(failure)?)?;
        let ui = Ui::new()?;
        tree.mount(tree.root(), view::screen(ui.clone()))?;

        // The worker sends data before waking so one coalesced Wake can drain all replies.
        let (wake_worker, work) = mpsc::channel();
        let (reply, replies) = mpsc::channel();
        let waker = context.waker();
        thread::Builder::new()
            .name("window-lab-worker".into())
            .spawn(move || {
                while work.recv().is_ok() {
                    if reply.send(()).is_err() || waker.wake().is_err() {
                        break;
                    }
                }
            })
            .map_err(failure)?;
        Ok(Self {
            context,
            ui,
            commands: Vec::new(),
            last_request: 0,
            next_tick: None,
            wake_worker,
            replies,
            observer,
        })
    }

    fn act(&mut self, action: Action) -> WindowResult {
        self.last_request = self
            .last_request
            .checked_add(1)
            .ok_or_else(|| failure("request IDs exhausted"))?;
        let id = RequestId(self.last_request);
        let command = match action {
            Action::Copy => PlatformCommand::Clipboard(ClipboardRequest::Write {
                id,
                text: self.ui.note.get()?,
            }),
            Action::Open | Action::Save => PlatformCommand::FilePanel(FilePanelRequest {
                id,
                kind: if matches!(action, Action::Open) {
                    FilePanelKind::Open
                } else {
                    FilePanelKind::Save {
                        suggested_name: Some("notes.txt".into()),
                    }
                },
            }),
            Action::Wake => return self.wake_worker.send(()).map_err(failure),
            Action::New => {
                let observer = self.observer.clone();
                return self
                    .context
                    .open_window(AppWindow::try_hosted(attributes(), move |context, tree| {
                        Self::mount(context, tree, observer)
                    }))
                    .map_err(failure);
            }
        };
        self.commands.push(command);
        Ok(())
    }

    fn update_clock(&mut self, now: Duration) -> WindowResult {
        let at = self.next_tick.get_or_insert(now.saturating_add(SECOND));
        if now >= *at {
            *at = now.saturating_add(SECOND);
            let ticks = self.ui.ticks.get()?.saturating_add(1);
            self.ui.ticks.set(ticks)?;
            if let Some(observer) = &self.observer {
                let _ = observer.send(Observation::Tick(ticks));
            }
        }
        Ok(())
    }
}

impl WindowHost for Lab {
    fn event(
        &mut self,
        event: &WindowEvent,
        _tree: &mut UiTree,
        turn: &mut HostTurn<'_>,
    ) -> WindowResult {
        self.update_clock(turn.now)?;
        if let Some(action) = self.ui.action.take() {
            self.act(action)?;
        }
        let status = match event {
            WindowEvent::Wake => {
                let count = self.replies.try_iter().count();
                if count == 0 {
                    return Ok(());
                }
                let total = self.ui.wakes.get()?.saturating_add(count);
                self.ui.wakes.set(total)?;
                if let Some(observer) = &self.observer {
                    let _ = observer.send(Observation::Woke(total));
                }
                "Received a reply from the worker.".to_owned()
            }
            WindowEvent::FilePanel { result, .. } => match result {
                Ok(Some(path)) => format!("Selected {}", path.display()),
                Ok(None) => "No path selected.".into(),
                Err(error) => error.clone(),
            },
            WindowEvent::Clipboard { result, .. } => match result {
                Ok(ClipboardResponse::Written) => "Copied the note to the clipboard.".into(),
                Err(error) => error.clone(),
                _ => return Ok(()),
            },
            _ => return Ok(()),
        };
        self.ui.status.set_if_changed(status)?;
        Ok(())
    }

    fn next_deadline(&self) -> Option<Duration> {
        self.next_tick
    }

    fn flush_platform(
        &mut self,
        _tree: &mut UiTree,
        _viewport: Size,
        commands: &mut Vec<PlatformCommand>,
    ) -> WindowResult {
        commands.append(&mut self.commands);
        Ok(())
    }

    fn frame_submitted(&mut self, tree: &UiTree, _frame: FrameSubmission) {
        if let Some(observer) = &self.observer {
            let _ = observer.send(Observation::Frame(
                self.context.window_id(),
                headless::targets(tree, &self.ui),
            ));
        }
    }
}

fn failure(error: impl std::fmt::Display) -> Error {
    Error::Application(error.to_string())
}
