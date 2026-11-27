//! Native oxiview controls with a window-free input replay and PNG export.

mod headless;
#[cfg(all(target_os = "macos", feature = "native-smoke"))]
mod native_probe;
mod view;

use oxiview::style::linear::LinearPalette;
use oxiview::style::{AppearanceMode, Theme};
use oxiview::text::TextSystem;
use oxiview::widgets::collection::VirtualList;
use oxiview::widgets::controls::{
    Button, Scrollbar, ScrollbarAxis, ScrollbarMetrics, Segmented, TextField, Toggle, ToggleKind,
};
#[cfg(all(target_os = "macos", feature = "native-smoke"))]
use oxiview::window::FrameSubmission;
use oxiview::window::{Error, FrameTiming};
use oxiview::{
    HostTurn, ManagedWindow, Point, Size, UiTree, WindowAttributes, WindowHost, ui_error,
};
use oxiview::{desktop::SystemPreferences, desktop::WindowEvent};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;
use view::{COUNT, ROW_HEIGHT};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
pub(crate) type AppResult<T = ()> = std::result::Result<T, Error>;

const USAGE: &str = "Usage: widget-gallery [--headless | --render <directory> | --help]";
pub(crate) const DEFAULT_NAME: &str = "Studio";

fn main() -> Result {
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

pub(crate) fn select_appearance(window: &mut ManagedWindow<Gallery>, index: usize) -> AppResult {
    let mode = if index == 0 {
        AppearanceMode::Light
    } else {
        AppearanceMode::Dark
    };
    window.tree_mut().set_appearance_mode(mode)?;
    let segmented = window.host().controls.appearance.clone();
    let selected = usize::from(window.tree().linear_palette() == LinearPalette::dark());
    segmented.set_selected(window.tree_mut(), selected)?;
    Ok(())
}

pub(crate) fn open(deterministic: bool) -> AppResult<ManagedWindow<Gallery>> {
    let mut tree = UiTree::new().map_err(ui_error)?;
    let host = Gallery::mount(&mut tree, deterministic)?;
    Ok(ManagedWindow::new(tree, view::SIZE, host))
}

struct Controls {
    appearance: Segmented,
    name: TextField,
    numbers: Toggle,
    reset: Button,
    apply: Button,
    finish: Button,
    scrollbar: Scrollbar,
}

pub(crate) enum Intent {
    Appearance(usize),
    Numbers(bool),
    Reset,
    Apply,
    Finish,
    Scroll(f64),
}

#[derive(Clone, Default)]
struct Intents(Rc<RefCell<VecDeque<Intent>>>);

impl Intents {
    fn push(&self, intent: Intent) {
        self.0.borrow_mut().push_back(intent);
    }

    fn next(&self) -> Option<Intent> {
        self.0.borrow_mut().pop_front()
    }
}

pub(crate) struct Gallery {
    pub(crate) controls: Controls,
    labels: view::Labels,
    pub(crate) nodes: view::Nodes,
    intents: Intents,
    pub(crate) records: VirtualList,
    pub(crate) numbered: bool,
    range: std::ops::Range<usize>,
    pub(crate) validation: Option<&'static str>,
    pub(crate) pending_name: Option<String>,
    last_viewport: Size,
    #[cfg(all(target_os = "macos", feature = "native-smoke"))]
    pub(crate) native_observer: Option<native_probe::Observer>,
}

impl Gallery {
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
        tree.set_theme(Theme::from_toml(include_str!("theme.toml")).map_err(app_error)?)?;
        let controls = Controls {
            appearance: Segmented::default(),
            name: TextField::new("Studio!"),
            numbers: Toggle::default(),
            reset: Button::default(),
            apply: Button::default(),
            finish: Button::default(),
            scrollbar: Scrollbar::default(),
        };
        let labels = view::Labels::new(deterministic);
        let intents = Intents::default();
        let nodes = view::mount(tree, &controls, &labels, &intents)?;
        let mut records = VirtualList::new(ROW_HEIGHT, 2).map_err(app_error)?;
        records.set_rows(1..=COUNT as u64).map_err(app_error)?;
        let mut gallery = Self {
            controls,
            labels,
            nodes,
            intents,
            records,
            numbered: true,
            range: 0..0,
            validation: None,
            pending_name: None,
            last_viewport: view::SIZE,
            #[cfg(all(target_os = "macos", feature = "native-smoke"))]
            native_observer: None,
        };
        gallery.validate(tree, Duration::ZERO)?;
        gallery
            .controls
            .finish
            .set_enabled(tree, false)
            .map_err(ui_error)?;
        gallery.sync_layout(tree, view::SIZE, false)?;
        Ok(gallery)
    }

    fn sync_appearance(&mut self, tree: &mut UiTree) -> AppResult {
        let index = usize::from(tree.linear_palette() == LinearPalette::dark());
        self.controls
            .appearance
            .set_selected(tree, index)
            .map_err(ui_error)?;
        Ok(())
    }

    fn validate(&mut self, tree: &mut UiTree, _now: Duration) -> AppResult {
        let control = &self.controls.name;
        let model = control.editor();
        let editor = model.borrow();
        let name = editor.source().trim();
        let error = if name.is_empty() {
            Some("Enter a workspace name.")
        } else if name.chars().count() > 32 {
            Some("Use 32 characters or fewer.")
        } else if !name
            .chars()
            .all(|character| character.is_alphanumeric() || character == ' ' || character == '-')
        {
            Some("Use letters, numbers, spaces or hyphens.")
        } else {
            None
        };
        drop(editor);
        if error != self.validation {
            control.set_error(tree, error).map_err(ui_error)?;
            self.validation = error;
        }
        control.sync_value(tree).map_err(ui_error)?;
        Ok(())
    }

    fn perform(&mut self, tree: &mut UiTree, now: Duration, intent: Intent) -> AppResult {
        match intent {
            Intent::Appearance(index) => {
                let mode = if index == 0 {
                    AppearanceMode::Light
                } else {
                    AppearanceMode::Dark
                };
                tree.set_appearance_mode(mode)?;
                self.sync_appearance(tree)?;
            }
            Intent::Numbers(checked) => {
                self.controls
                    .numbers
                    .set_checked(tree, ToggleKind::Checkbox, checked)?;
                self.numbered = checked;
                self.records.clear(tree).map_err(app_error)?;
            }
            Intent::Scroll(y) => {
                tree.set_scroll_offset(self.nodes.viewport, Point::new(0., y))?;
            }
            Intent::Apply if self.validation.is_none() && self.pending_name.is_none() => {
                let name = self
                    .controls
                    .name
                    .editor()
                    .borrow()
                    .source()
                    .trim()
                    .to_owned();
                self.pending_name = Some(name);
                self.controls.apply.set_loading(tree, true)?;
                self.controls.finish.set_enabled(tree, true)?;
                tree.set_text(
                    self.nodes.status,
                    "Applying name… Select Finish to complete.",
                )?;
            }
            Intent::Finish => {
                if let Some(name) = self.pending_name.take() {
                    self.end_apply(tree)?;
                    tree.set_text(self.nodes.status, format!("Applied “{name}”."))?;
                }
            }
            Intent::Reset => {
                let model = self.controls.name.editor();
                let mut editor = model.borrow_mut();
                let end = editor.source().len();
                editor
                    .replace(0..end, DEFAULT_NAME, now)
                    .map_err(app_error)?;
                drop(editor);
                if let Some(field) = self.controls.name.node() {
                    tree.refresh_editor(field)?;
                }
                self.validate(tree, now)?;
                self.pending_name = None;
                self.end_apply(tree)?;
                tree.set_text(self.nodes.status, "Name reset. Ready to apply.")?;
            }
            Intent::Apply => {
                if self.validation.is_some()
                    && let Some(name) = self.controls.name.node()
                {
                    tree.focus(name)?;
                }
            }
        }
        Ok(())
    }

    fn end_apply(&mut self, tree: &mut UiTree) -> AppResult {
        self.controls.apply.set_loading(tree, false)?;
        self.controls.finish.set_enabled(tree, false)?;
        Ok(())
    }

    fn sync_layout(&mut self, tree: &mut UiTree, viewport: Size, resized: bool) -> AppResult {
        let node = self.nodes.viewport;
        // Row wrappers copy the measured viewport width. That measurement moves by a
        // fraction of a point after the wrappers, range label, or thumb are written,
        // so repeat until a pass places nothing new.
        for pass in 0..4 {
            tree.layout(viewport)?;
            self.nodes.sync_page_extent(tree, viewport)?;
            if pass == 0
                && resized
                && let Some(focused) = tree.focused_node()
            {
                tree.reveal_node(focused)?;
            }
            let visible = tree.bounds(node)?.size();
            tree.set_scroll_content_extent(
                node,
                Size::new(visible.width(), self.records.total_height()),
            )?;
            let offset = tree.scroll_offset(node)?.y();
            let numbered = self.numbered;
            let stats = self
                .records
                .reconcile(tree, node, offset, visible, |row| {
                    self.labels.record(row, numbered)
                })
                .map_err(app_error)?;
            let range = self.records.visible_rows(offset, visible.height());
            let range_changed = range != self.range;
            if range_changed {
                tree.set_text(
                    self.nodes.range,
                    format!("{}–{} of {COUNT}", range.start + 1, range.end),
                )?;
                self.range = range;
            }
            let maximum = tree.scroll_max_offset(node)?.y();
            let thumb_changed = self.controls.scrollbar.update(
                tree,
                ScrollbarAxis::Vertical,
                ScrollbarMetrics {
                    viewport: visible.height(),
                    maximum,
                    offset,
                },
            )?;
            if stats.constructed == 0
                && stats.disposed == 0
                && stats.repositioned == 0
                && !range_changed
                && !thumb_changed
            {
                break;
            }
        }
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
        self.validate(tree, turn.now)?;
        while let Some(intent) = self.intents.next() {
            self.perform(tree, turn.now, intent)?;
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
