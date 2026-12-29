//! Shared Widget Gallery model and retained view for desktop and WebGPU.

#[cfg(any(not(target_arch = "wasm32"), feature = "web-probes"))]
mod assertions;
#[cfg(not(target_arch = "wasm32"))]
mod headless;
#[cfg(all(target_os = "macos", feature = "native-smoke"))]
mod native_probe;
mod view;
#[cfg(target_arch = "wasm32")]
pub mod web;

#[cfg(not(target_arch = "wasm32"))]
use oxiview::style::AppearanceMode;
use oxiview::style::Theme;
use oxiview::style::linear::LinearPalette;
#[cfg(not(target_arch = "wasm32"))]
use oxiview::text::TextSystem;
use oxiview::widgets::collection::VirtualList;
use oxiview::widgets::controls::{Button, ScrollViewport, Scrollbar, Segmented, TextField, Toggle};
#[cfg(all(target_os = "macos", feature = "native-smoke"))]
use oxiview::window::FrameSubmission;
use oxiview::window::{Error, FrameTiming};
use oxiview::{
    HostTurn, Scope, Signal, Size, UiTree, WindowHost, effect, reactive::untrack, signal, ui_error,
};
#[cfg(not(target_arch = "wasm32"))]
use oxiview::{ManagedWindow, WindowAttributes};
use oxiview::{desktop::SystemPreferences, desktop::WindowEvent};
#[cfg(not(target_arch = "wasm32"))]
use std::cell::RefCell;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::rc::Rc;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;
use view::{COUNT, ROW_HEIGHT};

#[cfg(not(target_arch = "wasm32"))]
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
pub(crate) type AppResult<T = ()> = std::result::Result<T, Error>;

#[cfg(not(target_arch = "wasm32"))]
const USAGE: &str = "Usage: widget-gallery [--headless | --render <directory> | --help]";
pub(crate) const DEFAULT_NAME: &str = "Studio";

/// Parses desktop arguments and runs the native or headless Gallery.
///
/// # Errors
/// Returns an invalid argument, host or rendering error.
#[cfg(not(target_arch = "wasm32"))]
#[expect(
    clippy::print_stdout,
    reason = "this command reports its results and errors to the terminal"
)]
pub fn run() -> Result {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next(), args.next()) {
        (None, None, None) => native(),
        (Some(mode), None, None) if mode == "--headless" => headless::exercise(),
        #[cfg(all(target_os = "macos", feature = "native-smoke"))]
        (Some(mode), None, None) if mode == "--native-smoke" => native_probe::run(),
        (Some(mode), Some(directory), None) if mode == "--render" => {
            headless::render(Path::new(&directory))
        }
        (Some(mode), None, None) if mode == "--help" || mode == "-h" => {
            println!("{USAGE}");
            #[cfg(all(target_os = "macos", feature = "native-smoke"))]
            println!("  --native-smoke  Check the native Gallery and Metal presentation");
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn native() -> Result {
    oxiview::run_hosted(
        WindowAttributes {
            title: "Widget Gallery".into(),
            logical_size: view::SIZE,
            resize_timeout: Duration::from_millis(250),
        },
        |_, tree| Gallery::mount(tree, false),
    )?;
    Ok(())
}

pub(crate) fn app_error(error: impl std::fmt::Display) -> Error {
    Error::Application(error.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn select_appearance(window: &mut ManagedWindow<Gallery>, index: usize) -> AppResult {
    let mode = if index == 0 {
        AppearanceMode::Light
    } else {
        AppearanceMode::Dark
    };
    window.tree_mut().set_appearance_mode(mode)?;
    let selected = usize::from(window.tree().linear_palette() == LinearPalette::dark());
    window
        .host()
        .signals
        .appearance
        .set_if_changed(selected)
        .map_err(app_error)?;
    let viewport = window.viewport();
    window
        .tree_mut()
        .flush_updates(viewport, |_, _, _| {})
        .map_err(ui_error)?;
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn open(deterministic: bool) -> AppResult<ManagedWindow<Gallery>> {
    let mut tree = UiTree::new().map_err(ui_error)?;
    let host = Gallery::mount(&mut tree, deterministic)?;
    Ok(ManagedWindow::new(tree, view::SIZE, host))
}

fn validate_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    if name.is_empty() {
        Some("Enter a workspace name.".into())
    } else if name.chars().count() > 32 {
        Some("Use 32 characters or fewer.".into())
    } else if !name
        .chars()
        .all(|character| character.is_alphanumeric() || character == ' ' || character == '-')
    {
        Some("Use letters, numbers, spaces or hyphens.".into())
    } else {
        None
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Signals {
    pub(crate) appearance: Signal<usize>,
    pub(crate) name: Signal<String>,
    pub(crate) error: Signal<Option<String>>,
    pub(crate) numbered: Signal<bool>,
    pub(crate) loading: Signal<bool>,
    pub(crate) finish_enabled: Signal<bool>,
    pub(crate) pending_name: Signal<Option<String>>,
    pub(crate) status: Signal<String>,
    pub(crate) range_text: Signal<String>,
}

pub(crate) struct Controls {
    pub(crate) appearance: Segmented,
    pub(crate) name: TextField,
    pub(crate) numbers: Toggle,
    pub(crate) reset: Button,
    pub(crate) apply: Button,
    pub(crate) finish: Button,
    pub(crate) records_viewport: ScrollViewport,
    pub(crate) scrollbar: Scrollbar,
}

pub(crate) struct Gallery {
    _scope: Scope,
    pub(crate) signals: Signals,
    pub(crate) controls: Controls,
    labels: view::Labels,
    pub(crate) nodes: view::Nodes,
    pub(crate) records: VirtualList,
    last_numbered: bool,
    range: std::ops::Range<usize>,
    last_viewport: Size,
    #[cfg(all(target_os = "macos", feature = "native-smoke"))]
    pub(crate) native_observer: Option<native_probe::Observer>,
}

impl Gallery {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn mount(tree: &mut UiTree, deterministic: bool) -> AppResult<Self> {
        if deterministic {
            let mut system = TextSystem::without_system_fonts();
            system
                .register_font(
                    include_bytes!("../../../crates/oxiview-text/tests/fonts/NotoSans.ttf")
                        .to_vec(),
                )
                .map_err(app_error)?;
            tree.set_text_system(Rc::new(RefCell::new(system)));
        }
        Self::mount_records(tree, deterministic, COUNT)
    }

    fn mount_records(tree: &mut UiTree, deterministic: bool, count: usize) -> AppResult<Self> {
        tree.set_theme(Theme::from_toml(include_str!("theme.toml")).map_err(app_error)?)?;
        let initial_name = "Studio!";
        let initial_appearance = usize::from(tree.linear_palette() == LinearPalette::dark());
        let scope = Scope::new().map_err(app_error)?;
        let signals = scope
            .owner()
            .run(|| {
                let appearance = signal(initial_appearance)?;
                let name = signal(initial_name.to_owned())?;
                let error = signal(validate_name(initial_name))?;
                let numbered = signal(true)?;
                let loading = signal(false)?;
                let finish_enabled = signal(false)?;
                let pending_name = signal(None)?;
                let status = signal("No name applied.".to_owned())?;
                let range_text = signal(String::new())?;
                effect(move || {
                    let current = name.get()?;
                    error.set_if_changed(validate_name(&current))?;
                    Ok(())
                })?;
                Ok(Signals {
                    appearance,
                    name,
                    error,
                    numbered,
                    loading,
                    finish_enabled,
                    pending_name,
                    status,
                    range_text,
                })
            })
            .map_err(app_error)?;

        let controls = Controls {
            appearance: Segmented::default(),
            name: TextField::new(initial_name),
            numbers: Toggle::default(),
            reset: Button::default(),
            apply: Button::default(),
            finish: Button::default(),
            records_viewport: ScrollViewport::default(),
            scrollbar: Scrollbar::default(),
        };
        let labels = view::Labels::new(deterministic);
        let nodes = view::mount(tree, &controls, &labels, signals)?;
        let mut records = VirtualList::new(ROW_HEIGHT, 2).map_err(app_error)?;
        records.set_rows(1..=count as u64).map_err(app_error)?;
        let mut gallery = Self {
            _scope: scope,
            signals,
            controls,
            labels,
            nodes,
            records,
            last_numbered: true,
            range: 0..0,
            last_viewport: view::SIZE,
            #[cfg(all(target_os = "macos", feature = "native-smoke"))]
            native_observer: None,
        };
        gallery.sync_layout(tree, view::SIZE, false)?;
        Ok(gallery)
    }

    pub(crate) fn is_invalid(&self) -> bool {
        untrack(|| self.signals.error.get())
            .ok()
            .flatten()
            .is_some()
    }

    pub(crate) fn pending_name(&self) -> Option<String> {
        untrack(|| self.signals.pending_name.get()).ok().flatten()
    }

    pub(crate) fn numbered(&self) -> bool {
        untrack(|| self.signals.numbered.get()).unwrap_or(true)
    }

    fn sync_appearance(&mut self, tree: &mut UiTree) -> AppResult {
        let index = usize::from(tree.linear_palette() == LinearPalette::dark());
        self.signals
            .appearance
            .set_if_changed(index)
            .map_err(app_error)?;
        tree.flush_updates(self.last_viewport, |_, _, _| {})
            .map_err(ui_error)?;
        Ok(())
    }

    fn sync_layout(&mut self, tree: &mut UiTree, viewport: Size, resized: bool) -> AppResult {
        let node = self.nodes.viewport;
        let numbered = self.numbered();
        if numbered != self.last_numbered {
            self.last_numbered = numbered;
            self.records.clear(tree).map_err(app_error)?;
        }
        // Row wrappers copy the measured viewport width. Repeat until virtual rows
        // and the range caption settle; ScrollViewport and Scrollbar synchronize automatically.
        for pass in 0..4 {
            tree.layout(viewport)?;
            if pass == 0
                && resized
                && let Some(focused) = tree.focused_node()
            {
                tree.reveal_node(focused)?;
            }
            let visible = tree.bounds(node)?.size();
            let extent_changed = tree.set_scroll_content_extent(
                node,
                Size::new(visible.width(), self.records.total_height()),
            )?;
            let offset = tree.scroll_offset(node)?.y();
            let stats = self
                .records
                .reconcile(tree, node, offset, visible, |row| {
                    self.labels.record(row, numbered)
                })
                .map_err(app_error)?;
            let range = self.records.visible_rows(offset, visible.height());
            let range_changed = range != self.range;
            if range_changed {
                self.signals
                    .range_text
                    .set_if_changed(format!(
                        "{}–{} of {}",
                        range.start + 1,
                        range.end,
                        self.records.len()
                    ))
                    .map_err(app_error)?;
                tree.flush_updates(viewport, |_, _, _| {})
                    .map_err(ui_error)?;
                self.range = range;
            }
            if stats.constructed == 0
                && stats.disposed == 0
                && stats.repositioned == 0
                && !range_changed
                && !extent_changed
            {
                break;
            }
        }
        tree.layout(viewport)?;
        Ok(())
    }
}

impl WindowHost for Gallery {
    fn preferences_changed(
        &mut self,
        tree: &mut UiTree,
        _viewport: Size,
        _preferences: SystemPreferences,
    ) -> AppResult {
        self.sync_appearance(tree)
    }

    fn event(
        &mut self,
        event: &WindowEvent,
        tree: &mut UiTree,
        turn: &mut HostTurn<'_>,
    ) -> AppResult {
        let resized = turn.viewport != self.last_viewport;
        if resized {
            self.nodes.resize(tree, self.last_viewport, turn.viewport)?;
            self.last_viewport = turn.viewport;
        }
        self.sync_layout(tree, turn.viewport, resized)?;
        #[cfg(all(target_os = "macos", feature = "native-smoke"))]
        if let Some(observer) = &self.native_observer {
            observer.record(self, tree, event)?;
        }
        #[cfg(not(all(target_os = "macos", feature = "native-smoke")))]
        let _ = event;
        Ok(())
    }

    fn before_paint(
        &mut self,
        tree: &mut UiTree,
        viewport: Size,
        resized: bool,
        _timing: FrameTiming,
    ) -> AppResult {
        if resized {
            self.nodes.resize(tree, self.last_viewport, viewport)?;
            self.last_viewport = viewport;
            self.sync_layout(tree, viewport, resized)?;
        }
        Ok(())
    }

    #[cfg(all(target_os = "macos", feature = "native-smoke"))]
    fn frame_submitted(&mut self, _tree: &UiTree, frame: FrameSubmission) {
        if let Some(observer) = &self.native_observer {
            observer.record_submission(frame);
        }
    }
}
