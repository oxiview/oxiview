//! Each project owns its state, UI tree and desktop request identities.

use crate::{
    preview::Preview,
    replay,
    view::{Backdrop, WorkbenchView},
};
use oxiview::{
    AppContext, AppWindow, HostTurn, Point, Size, UiTree, WindowAttributes, WindowHost,
    desktop::{
        ClipboardContents, DesktopCapabilities, DesktopCommand, DesktopEvent, DesktopRequest,
        DesktopResponse, DropAcceptance, DropPayload, Menu, MenuItem, MenuItemId, OpenPanelKind,
        PlatformCommand, RequestId, SystemPreferences, TitleBarStyle, WindowChrome, WindowEvent,
        WindowMaterial,
    },
    window::{Error, FrameSubmission},
};
use std::{
    collections::{HashMap, VecDeque},
    fmt,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::Sender,
    },
    time::Duration,
};

const WINDOW_SIZE: Size = Size::new(900., 650.);

pub(super) fn app_error(error: impl fmt::Display) -> Error {
    Error::Application(error.to_string())
}

#[derive(Clone, Copy)]
pub(super) enum ThreadMode {
    Dedicated,
    Shared,
}

impl fmt::Display for ThreadMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Dedicated => "dedicated",
            Self::Shared => "shared",
        })
    }
}

#[derive(Clone)]
pub(super) struct Workspace {
    mode: ThreadMode,
    next_project: Arc<AtomicU64>,
    replay: Option<Sender<replay::WindowReady>>,
    #[cfg(target_os = "macos")]
    native_smoke: Option<crate::native_smoke::Session>,
}

impl Workspace {
    pub(super) fn new(mode: ThreadMode, replay: Option<Sender<replay::WindowReady>>) -> Self {
        Self {
            mode,
            next_project: Arc::new(AtomicU64::new(3)),
            replay,
            #[cfg(target_os = "macos")]
            native_smoke: None,
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn with_native_smoke(mut self, session: crate::native_smoke::Session) -> Self {
        self.native_smoke = Some(session);
        self
    }

    pub(super) fn windows(&self) -> Vec<AppWindow> {
        [Project(1), Project(2)]
            .into_iter()
            .map(|project| self.window(project))
            .collect()
    }

    fn window_attributes(&self, project: Project) -> WindowAttributes {
        WindowAttributes {
            title: format!("{} — Desktop Workbench", project.name()),
            logical_size: project.window_size(),
            resize_timeout: Duration::from_millis(250),
        }
    }

    fn window(&self, project: Project) -> AppWindow {
        let attributes = self.window_attributes(project);
        match self.mode {
            ThreadMode::Dedicated => {
                let workspace = self.clone();
                AppWindow::try_hosted(attributes, move |context, tree| {
                    Workbench::new(context, tree, workspace, project)
                })
            }
            ThreadMode::Shared => {
                let workspace = self.clone();
                AppWindow::try_shared_hosted(attributes, move |context, tree| {
                    Workbench::new(context, tree, workspace, project)
                })
            }
        }
    }

    fn open(&self, context: &AppContext) -> crate::Result<()> {
        let number = self
            .next_project
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |number| {
                number.checked_add(1)
            })
            .map_err(|_| "Project numbers exhausted")?;
        let project = Project(number);
        match self.mode {
            ThreadMode::Dedicated => {
                context.open_window(self.window(project))?;
            }
            ThreadMode::Shared => {
                let workspace = self.clone();
                context.try_open_shared_hosted(
                    self.window_attributes(project),
                    move |context, tree| Workbench::new(context, tree, workspace, project),
                )?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub(super) struct Project(pub(super) u64);

impl Project {
    pub(super) fn window_size(self) -> Size {
        if self.0 == 2 {
            Size::new(846., 600.)
        } else {
            WINDOW_SIZE
        }
    }

    pub(super) fn name(self) -> String {
        match self.0 {
            1 => "Cedar Atlas".into(),
            2 => "Harbor Notes".into(),
            n => format!("Untitled Project {}", n - 2),
        }
    }

    pub(super) fn note(self) -> String {
        match self.0 {
            1 => "Cedar Atlas field note: collect trail maps and route photos.".into(),
            2 => "Harbor Notes field note: collect tide tables and pier photos.".into(),
            _ => format!(
                "{} field note: a place to collect project material.",
                self.name()
            ),
        }
    }

    pub(super) fn palette(self) -> [[u8; 3]; 3] {
        match self.0 {
            1 => [[35, 94, 77], [79, 144, 121], [164, 208, 180]],
            2 => [[139, 66, 47], [200, 109, 74], [246, 190, 129]],
            _ => [[58, 75, 128], [103, 127, 177], [180, 198, 228]],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FileSource {
    Attached,
    Dropped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Attachment {
    pub(super) path: PathBuf,
    pub(super) source: FileSource,
}

pub(super) struct ProjectState {
    pub(super) project: Project,
    pub(super) folder: Option<PathBuf>,
    pub(super) attachments: Vec<Attachment>,
    pub(super) pasted_text: Option<String>,
    pub(super) dropped_text: Option<String>,
    pub(super) sample: Preview,
    pub(super) pasted_png: Option<Preview>,
    pub(super) chrome: WindowChrome,
    pub(super) status: String,
}

impl ProjectState {
    fn new(project: Project) -> Result<Self, Error> {
        Ok(Self {
            project,
            folder: None,
            attachments: Vec::new(),
            pasted_text: None,
            dropped_text: None,
            sample: Preview::sample(project.palette()).map_err(app_error)?,
            pasted_png: None,
            chrome: WindowChrome::default(),
            status: "Ready".into(),
        })
    }

    pub(super) fn image(&self) -> &Preview {
        self.pasted_png.as_ref().unwrap_or(&self.sample)
    }

    fn attach(&mut self, paths: Vec<PathBuf>, source: FileSource) -> usize {
        let previous = self.attachments.len();
        for path in paths {
            if !self.attachments.iter().any(|entry| entry.path == path) {
                self.attachments.push(Attachment { path, source });
            }
        }
        self.attachments.len() - previous
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u64)]
pub(super) enum Action {
    NewWindow = 1,
    ChooseFolder,
    AttachFiles,
    CopyText,
    Paste,
    CopyPng,
    ToggleMaterial,
    ToggleTitleBar,
}

impl Action {
    const GROUPS: [(&str, &[Self]); 3] = [
        (
            "Project",
            &[Self::NewWindow, Self::ChooseFolder, Self::AttachFiles],
        ),
        ("Clipboard", &[Self::CopyText, Self::CopyPng, Self::Paste]),
        ("View", &[Self::ToggleMaterial, Self::ToggleTitleBar]),
    ];

    pub(super) fn id(self) -> MenuItemId {
        MenuItemId(self as u64)
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::NewWindow => "New Window",
            Self::ChooseFolder => "Choose Folder…",
            Self::AttachFiles => "Attach Files…",
            Self::CopyText => "Copy Text",
            Self::Paste => "Paste",
            Self::CopyPng => "Copy PNG",
            Self::ToggleMaterial => "Switch Material",
            Self::ToggleTitleBar => "Switch Title Bar",
        }
    }

    fn available(self, desktop: DesktopCapabilities) -> bool {
        match self {
            Self::NewWindow => true,
            Self::ChooseFolder => desktop.open_folders,
            Self::AttachFiles => desktop.open_multiple_files,
            Self::CopyText | Self::Paste | Self::CopyPng => desktop.rich_clipboard,
            Self::ToggleMaterial => desktop.window_material,
            Self::ToggleTitleBar => desktop.extended_title_bar,
        }
    }

    fn menus(desktop: DesktopCapabilities) -> Vec<Menu> {
        Self::GROUPS
            .into_iter()
            .map(|(title, actions)| Menu {
                title: title.into(),
                items: actions
                    .iter()
                    .map(|action| MenuItem::Action {
                        id: action.id(),
                        title: action.label().into(),
                        enabled: action.available(desktop),
                    })
                    .collect(),
            })
            .collect()
    }

    fn from_menu(id: MenuItemId) -> Option<Self> {
        Self::GROUPS
            .into_iter()
            .flat_map(|(_, actions)| actions.iter().copied())
            .find(|action| action.id() == id)
    }
}

pub(super) type Actions = std::rc::Rc<std::cell::RefCell<VecDeque<Action>>>;

enum Pending {
    Setup,
    Panel(OpenPanelKind),
    Copy(&'static str),
    Paste,
    Chrome(WindowChrome),
    DragStarting,
    DragActive,
}

struct Workbench {
    context: AppContext,
    workspace: Workspace,
    ui: WorkbenchView,
    state: ProjectState,
    actions: Actions,
    request_sequence: u64,
    pending: HashMap<RequestId, Pending>,
    commands: Vec<PlatformCommand>,
    replay: Option<replay::Observer>,
    #[cfg(target_os = "macos")]
    native_smoke: Option<crate::native_smoke::Observer>,
}

impl Workbench {
    fn new(
        context: AppContext,
        tree: &mut UiTree,
        workspace: Workspace,
        project: Project,
    ) -> Result<Self, Error> {
        let desktop = context.capabilities().desktop;
        let state = ProjectState::new(project)?;
        let actions = Actions::default();
        let backdrop = if context.capabilities().native_surface {
            Backdrop::Native
        } else {
            Backdrop::Headless
        };
        let ui = WorkbenchView::mount(tree, &state, &actions, backdrop)?;
        let replay = workspace
            .replay
            .as_ref()
            .map(|sender| replay::Observer::new(sender, &context, project))
            .transpose()?;
        #[cfg(target_os = "macos")]
        let native_smoke = workspace
            .native_smoke
            .as_ref()
            .map(|session| session.observe(&context, project))
            .transpose()?;
        let mut app = Self {
            context,
            workspace,
            ui,
            state,
            actions,
            request_sequence: 0,
            pending: HashMap::new(),
            commands: Vec::new(),
            replay,
            #[cfg(target_os = "macos")]
            native_smoke,
        };
        if desktop.menus {
            app.request(
                DesktopCommand::SetMenu(Action::menus(desktop)),
                Pending::Setup,
            )?;
        }
        if desktop.file_drop || desktop.text_drop {
            app.request(
                DesktopCommand::SetDropAcceptance(DropAcceptance {
                    files: desktop.file_drop,
                    text: desktop.text_drop,
                }),
                Pending::Setup,
            )?;
        }
        Ok(app)
    }

    fn request(&mut self, command: DesktopCommand, pending: Pending) -> Result<(), Error> {
        self.request_sequence = self
            .request_sequence
            .checked_add(1)
            .ok_or_else(|| app_error("Desktop request IDs exhausted"))?;
        let id = RequestId(self.request_sequence);
        self.pending.insert(id, pending);
        self.commands
            .push(PlatformCommand::Desktop(DesktopRequest { id, command }));
        Ok(())
    }

    fn perform(&mut self, action: Action) -> Result<bool, Error> {
        if !action.available(self.context.capabilities().desktop) {
            self.state.status = format!(
                "{} is unavailable on this platform.",
                action.label().trim_end_matches('…'),
            );
            return Ok(true);
        }
        match action {
            Action::NewWindow => {
                self.state.status = match self.workspace.open(&self.context) {
                    Ok(()) => "New project window requested.".into(),
                    Err(error) => format!("Could not open a project window. {error}"),
                };
            }
            Action::ChooseFolder | Action::AttachFiles => {
                if self
                    .pending
                    .values()
                    .any(|pending| matches!(pending, Pending::Panel(_)))
                {
                    return Ok(false);
                }
                let kind = match action {
                    Action::ChooseFolder => OpenPanelKind::Folder,
                    _ => OpenPanelKind::MultipleFiles,
                };
                self.request(DesktopCommand::OpenPanel(kind), Pending::Panel(kind))?;
                self.state.status = match kind {
                    OpenPanelKind::Folder => "Choosing a project folder…",
                    OpenPanelKind::MultipleFiles => "Choosing files to attach…",
                }
                .into();
            }
            Action::CopyText | Action::CopyPng => {
                let (contents, label) = if action == Action::CopyText {
                    (
                        ClipboardContents {
                            text: Some(self.state.project.note()),
                            png: None,
                        },
                        "Project note",
                    )
                } else {
                    (
                        ClipboardContents {
                            text: None,
                            png: Some(self.state.image().png.clone()),
                        },
                        "PNG preview",
                    )
                };
                self.request(
                    DesktopCommand::WriteClipboard(contents),
                    Pending::Copy(label),
                )?;
                return Ok(false);
            }
            Action::Paste => {
                self.request(DesktopCommand::ReadClipboard, Pending::Paste)?;
                return Ok(false);
            }
            Action::ToggleMaterial | Action::ToggleTitleBar => {
                if self
                    .pending
                    .values()
                    .any(|pending| matches!(pending, Pending::Chrome(_)))
                {
                    return Ok(false);
                }
                let mut chrome = self.state.chrome;
                match action {
                    Action::ToggleMaterial => {
                        chrome.material = match chrome.material {
                            WindowMaterial::Opaque => WindowMaterial::Sidebar,
                            WindowMaterial::Sidebar => WindowMaterial::Opaque,
                        }
                    }
                    _ => {
                        chrome.title_bar = match chrome.title_bar {
                            TitleBarStyle::System => TitleBarStyle::Extended,
                            TitleBarStyle::Extended => TitleBarStyle::System,
                        }
                    }
                }
                self.request(
                    DesktopCommand::SetWindowChrome(chrome),
                    Pending::Chrome(chrome),
                )?;
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn begin_file_drag(&mut self, file: PathBuf) -> Result<bool, Error> {
        if !self.context.capabilities().desktop.drag_source {
            self.state.status = "File dragging is unavailable on this platform.".into();
            return Ok(true);
        }
        if !self
            .pending
            .values()
            .any(|pending| matches!(pending, Pending::DragStarting | Pending::DragActive))
        {
            self.request(
                DesktopCommand::BeginDrag(DropPayload {
                    files: vec![file],
                    text: None,
                }),
                Pending::DragStarting,
            )?;
        }
        Ok(false)
    }

    fn desktop(&mut self, event: &DesktopEvent) -> Result<bool, Error> {
        match event {
            DesktopEvent::MenuActivated(item) => match Action::from_menu(*item) {
                Some(action) => self.perform(action),
                None => Ok(false),
            },
            DesktopEvent::Dropped { position, payload } => {
                self.dropped(*position, payload.clone());
                Ok(true)
            }
            DesktopEvent::DragEnded { id, dropped } => {
                if !matches!(self.pending.get(id), Some(Pending::DragActive)) {
                    return Ok(false);
                }
                self.pending.remove(id);
                self.state.status = if *dropped {
                    "File dropped."
                } else {
                    "File drag canceled."
                }
                .into();
                Ok(true)
            }
            DesktopEvent::Response { id, result } => {
                if matches!(self.pending.get(id), Some(Pending::DragActive)) {
                    return Ok(false);
                }
                let Some(pending) = self.pending.remove(id) else {
                    return Ok(false);
                };
                self.state.status = match (pending, result) {
                    (Pending::Setup, Ok(DesktopResponse::Applied)) => return Ok(false),
                    (Pending::DragStarting, Ok(DesktopResponse::Applied)) => {
                        self.pending.insert(*id, Pending::DragActive);
                        "Dragging file…".into()
                    }
                    (Pending::DragStarting, Err(error)) => {
                        format!("Could not start file drag. {error}")
                    }
                    (Pending::Copy(label), Ok(DesktopResponse::Applied)) => {
                        format!("{label} copied to the clipboard.")
                    }
                    (Pending::Chrome(chrome), Ok(DesktopResponse::Applied)) => {
                        self.state.chrome = chrome;
                        "Window appearance updated.".into()
                    }
                    (Pending::Panel(kind), Ok(DesktopResponse::Panel(selection))) => {
                        self.panel(kind, selection.clone())
                    }
                    (Pending::Paste, Ok(DesktopResponse::Clipboard(contents))) => {
                        self.paste(contents.clone())
                    }
                    (_, Err(error)) => error.to_string(),
                    _ => "The desktop service returned an unexpected reply.".into(),
                };
                Ok(true)
            }
        }
    }

    fn panel(&mut self, kind: OpenPanelKind, selection: Option<Vec<PathBuf>>) -> String {
        let Some(mut paths) = selection else {
            return match kind {
                OpenPanelKind::Folder => "Folder selection canceled.",
                OpenPanelKind::MultipleFiles => "File selection canceled.",
            }
            .into();
        };
        match kind {
            OpenPanelKind::Folder if paths.len() == 1 => {
                self.state.folder = paths.pop();
                "Project folder updated.".into()
            }
            OpenPanelKind::MultipleFiles if !paths.is_empty() => {
                let added = self.state.attach(paths, FileSource::Attached);
                if added == 0 {
                    "The selected files are already in this project.".into()
                } else {
                    format!("Attached {added} {}.", file_word(added))
                }
            }
            _ => "The picker returned an invalid selection.".into(),
        }
    }

    fn paste(&mut self, contents: ClipboardContents) -> String {
        let has_text = contents.text.is_some();
        let has_png = contents.png.is_some();
        if let Some(text) = contents.text {
            self.state.pasted_text = Some(text);
        }
        if let Some(png) = contents.png {
            match Preview::decode(png) {
                Ok(preview) => self.state.pasted_png = Some(preview),
                Err(error) => return format!("PNG preview unavailable. {error}"),
            }
        }
        match (has_text, has_png) {
            (true, true) => "Pasted text and a PNG.",
            (true, false) => "Pasted clipboard text.",
            (false, true) => "Pasted a PNG.",
            (false, false) => "The clipboard has no text or PNG.",
        }
        .into()
    }

    fn dropped(&mut self, position: Point, payload: DropPayload) {
        let added = self.state.attach(payload.files, FileSource::Dropped);
        let has_text = payload.text.is_some();
        if let Some(text) = payload.text {
            self.state.dropped_text = Some(text);
        }
        let received = match (has_text, added) {
            (true, 0) => "Received dropped text".into(),
            (false, 0) => "The dropped files are already in this project".into(),
            (true, count) => format!("Received text and {count} new {}", file_word(count)),
            (false, count) => format!("Received {count} new {}", file_word(count)),
        };
        self.state.status = format!("{received} at ({:.0}, {:.0}).", position.x(), position.y());
    }
}

fn file_word(count: usize) -> &'static str {
    if count == 1 { "file" } else { "files" }
}

impl WindowHost for Workbench {
    fn preferences_changed(
        &mut self,
        tree: &mut UiTree,
        _viewport: Size,
        _preferences: SystemPreferences,
    ) -> Result<(), Error> {
        self.ui.apply_chrome(tree)?;
        Ok(())
    }

    fn event(
        &mut self,
        event: &WindowEvent,
        tree: &mut UiTree,
        turn: &mut HostTurn<'_>,
    ) -> Result<(), Error> {
        let mut changed = turn.dispatch.changed;
        let mut update = false;
        if let WindowEvent::PointerMoved { timestamp, .. } = *event
            && let Some(file) = self.ui.take_dragged_file()
        {
            // The native drag owns the rest of the stroke and may consume mouse-up.
            changed |= tree
                .dispatch(
                    &WindowEvent::PointerInterrupted { timestamp },
                    turn.viewport,
                    |_, _, _| {},
                )?
                .changed;
            update |= self.begin_file_drag(file)?;
        }
        #[cfg(target_os = "macos")]
        if matches!(event, WindowEvent::Wake)
            && let Some(command) = self.native_smoke.as_mut().and_then(|smoke| smoke.wake())
        {
            use crate::native_smoke::Command;
            match command {
                Command::Open => update |= self.perform(Action::NewWindow)?,
                Command::Repaint => {
                    self.state.status = "Window remained active after a peer closed.".into();
                    update = true;
                }
                Command::Close => self.commands.push(PlatformCommand::Close),
            }
        }
        if let WindowEvent::Desktop(event) = event {
            update |= self.desktop(event)?;
        }
        let actions = std::mem::take(&mut *self.actions.borrow_mut());
        for action in actions {
            update |= self.perform(action)?;
        }
        if update {
            self.ui.sync(tree, &self.state)?;
            changed = true;
        }
        if changed {
            turn.scheduler.invalidate();
        }
        if matches!(event, WindowEvent::Wake)
            && let Some(replay) = &self.replay
        {
            replay.snapshot(&self.state, self.pending.len(), &self.ui, tree)?;
        }
        Ok(())
    }

    fn flush_platform(
        &mut self,
        _tree: &mut UiTree,
        _viewport: Size,
        commands: &mut Vec<PlatformCommand>,
    ) -> Result<(), Error> {
        commands.append(&mut self.commands);
        Ok(())
    }

    fn frame_submitted(&mut self, _tree: &UiTree, frame: FrameSubmission) {
        if let Some(replay) = &mut self.replay {
            replay.frame_submitted(frame);
        }
        #[cfg(target_os = "macos")]
        if let Some(smoke) = &mut self.native_smoke {
            smoke.frame_submitted(frame);
        }
    }

    fn destroyed(&mut self, _tree: &mut UiTree) {
        let canceled = self.pending.len();
        self.pending.clear();
        self.commands.clear();
        if let Some(replay) = &self.replay {
            replay.destroyed(canceled);
        }
        #[cfg(target_os = "macos")]
        if let Some(smoke) = &self.native_smoke {
            smoke.destroyed();
        }
    }
}
