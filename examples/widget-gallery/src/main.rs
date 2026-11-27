//! Native oxiview controls with a window-free input replay and PNG export.

mod headless;
#[cfg(all(target_os = "macos", feature = "native-smoke"))]
mod native_probe;
mod view;

use oxiview_base::{Point, Size};
use oxiview_core::{EditorInputError, UiTree};
use oxiview_platform::{
    PhysicalSize, PlatformCommand, SystemPreferences, TextInputSnapshot, WindowEvent, WindowWaker,
};
use oxiview_style::{AppearanceMode, Theme, linear::LinearPalette};
use oxiview_widgets::{
    collection::VirtualList,
    controls::{
        self, Button, Scrollbar, ScrollbarAxis, ScrollbarMetrics, Segmented, TextField, Toggle,
        ToggleKind,
    },
};
use oxiview_window::{Application, Error, FrameTiming, PaintedScene, Scheduler};
use std::{cell::RefCell, collections::VecDeque, path::Path, rc::Rc, time::Duration};
use view::{COUNT, ROW_HEIGHT};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
type AppResult<T = ()> = std::result::Result<T, Error>;

const USAGE: &str = "Usage: widget-gallery [--headless | --render <directory> | --help]";
const DEFAULT_NAME: &str = "Studio";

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

#[cfg(target_os = "macos")]
fn native() -> Result {
    run_native(oxiview_platform_macos::MacOsPlatform::default(), || {
        Gallery::new(false)
    })
}

#[cfg(target_os = "macos")]
fn run_native(
    platform: oxiview_platform_macos::MacOsPlatform,
    gallery: impl FnOnce() -> AppResult<Gallery> + Send + 'static,
) -> Result {
    oxiview_app::run_macos(
        platform,
        oxiview_platform::WindowAttributes {
            title: "Widget Gallery".into(),
            logical_size: view::SIZE,
            resize_timeout: Duration::from_millis(250),
        },
        gallery,
    )?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn native() -> Result {
    Err("The native gallery requires macOS. Use --headless or --render on this platform.".into())
}

fn app_error(error: impl std::fmt::Display) -> Error {
    Error::Application(error.to_string())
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

enum Intent {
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

struct Gallery {
    tree: UiTree,
    controls: Controls,
    labels: view::Labels,
    nodes: view::Nodes,
    intents: Intents,
    records: VirtualList,
    numbered: bool,
    range: std::ops::Range<usize>,
    validation: Option<&'static str>,
    pending_name: Option<String>,
    viewport: Size,
    physical_size: PhysicalSize,
    now: Duration,
    published_input: Option<TextInputSnapshot>,
    #[cfg(all(target_os = "macos", feature = "native-smoke"))]
    native_observer: Option<native_probe::Observer>,
}

impl Gallery {
    fn new(deterministic: bool) -> AppResult<Self> {
        let mut tree = UiTree::new()?;
        controls::install_theme(&mut tree)?;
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
        let labels = view::Labels::new(deterministic)?;
        let intents = Intents::default();
        let nodes = view::mount(&mut tree, &controls, &labels, &intents)?;
        let mut records = VirtualList::new(ROW_HEIGHT, 2).map_err(app_error)?;
        records.set_rows(1..=COUNT as u64).map_err(app_error)?;
        let mut gallery = Self {
            tree,
            controls,
            labels,
            nodes,
            intents,
            records,
            numbered: true,
            range: 0..0,
            validation: None,
            pending_name: None,
            viewport: view::SIZE,
            physical_size: PhysicalSize {
                width: view::WIDTH,
                height: view::HEIGHT,
            },
            now: Duration::ZERO,
            published_input: None,
            #[cfg(all(target_os = "macos", feature = "native-smoke"))]
            native_observer: None,
        };
        gallery.validate()?;
        gallery
            .controls
            .finish
            .set_enabled(&mut gallery.tree, false)?;
        gallery.sync_layout(false)?;
        Ok(gallery)
    }

    fn sync_appearance(&mut self) -> AppResult {
        let index = usize::from(self.tree.linear_palette() == LinearPalette::dark());
        self.controls
            .appearance
            .set_selected(&mut self.tree, index)?;
        Ok(())
    }

    fn validate(&mut self) -> AppResult {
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
            .all(|c| c.is_alphanumeric() || c == ' ' || c == '-')
        {
            Some("Use letters, numbers, spaces or hyphens.")
        } else {
            None
        };
        drop(editor);
        if error != self.validation {
            control.set_error(&mut self.tree, error)?;
            self.validation = error;
        }
        control.sync_value(&mut self.tree)?;
        Ok(())
    }

    fn perform(&mut self, intent: Intent) -> AppResult {
        match intent {
            Intent::Appearance(index) => {
                let mode = if index == 0 {
                    AppearanceMode::Light
                } else {
                    AppearanceMode::Dark
                };
                self.tree.set_appearance_mode(mode)?;
                self.sync_appearance()?;
            }
            Intent::Numbers(checked) => {
                self.controls
                    .numbers
                    .set_checked(&mut self.tree, ToggleKind::Checkbox, checked)?;
                self.numbered = checked;
                self.records.clear(&mut self.tree).map_err(app_error)?;
            }
            Intent::Scroll(y) => {
                self.tree
                    .set_scroll_offset(self.nodes.viewport, Point::new(0., y))?;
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
                self.controls.apply.set_loading(&mut self.tree, true)?;
                self.controls.finish.set_enabled(&mut self.tree, true)?;
                self.tree.set_text(
                    self.nodes.status,
                    "Applying name… Select Finish to complete.",
                )?;
            }
            Intent::Finish => {
                if let Some(name) = self.pending_name.take() {
                    self.end_apply()?;
                    self.tree
                        .set_text(self.nodes.status, format!("Applied “{name}”."))?;
                }
            }
            Intent::Reset => {
                let model = self.controls.name.editor();
                let mut editor = model.borrow_mut();
                let end = editor.source().len();
                editor
                    .replace(0..end, DEFAULT_NAME, self.now)
                    .map_err(app_error)?;
                drop(editor);
                if let Some(field) = self.controls.name.node() {
                    self.tree.refresh_editor(field)?;
                }
                self.validate()?;
                self.pending_name = None;
                self.end_apply()?;
                self.tree
                    .set_text(self.nodes.status, "Name reset. Ready to apply.")?;
            }
            Intent::Apply => {
                if self.validation.is_some()
                    && let Some(name) = self.controls.name.node()
                {
                    self.tree.focus(name)?;
                }
            }
        }
        Ok(())
    }

    fn end_apply(&mut self) -> AppResult {
        self.controls.apply.set_loading(&mut self.tree, false)?;
        self.controls.finish.set_enabled(&mut self.tree, false)?;
        Ok(())
    }

    fn sync_layout(&mut self, resized: bool) -> AppResult {
        self.tree.layout(self.viewport)?;
        self.nodes.sync_page_extent(&mut self.tree, self.viewport)?;
        if resized && let Some(focused) = self.tree.focused_node() {
            self.tree.reveal_node(focused)?;
        }
        let node = self.nodes.viewport;
        let viewport = self.tree.bounds(node)?.size();
        self.tree.set_scroll_content_extent(
            node,
            Size::new(viewport.width(), self.records.total_height()),
        )?;
        let offset = self.tree.scroll_offset(node)?.y();
        let numbered = self.numbered;
        self.records
            .reconcile(&mut self.tree, node, offset, viewport, |row| {
                self.labels.record(row, numbered)
            })
            .map_err(app_error)?;

        let range = self.records.visible_rows(offset, viewport.height());
        if range != self.range {
            self.tree.set_text(
                self.nodes.range,
                format!("{}–{} of {COUNT}", range.start + 1, range.end),
            )?;
            self.range = range;
        }
        let maximum = self.tree.scroll_max_offset(node)?.y();
        self.controls.scrollbar.update(
            &mut self.tree,
            ScrollbarAxis::Vertical,
            ScrollbarMetrics {
                viewport: viewport.height(),
                maximum,
                offset,
            },
        )?;
        Ok(())
    }

    fn resize(&mut self, size: PhysicalSize, scale: f64) -> AppResult {
        let viewport = Size::new(
            f64::from(size.width) / scale,
            f64::from(size.height) / scale,
        );
        self.nodes.resize(&mut self.tree, self.viewport, viewport)?;
        self.physical_size = size;
        self.viewport = viewport;
        Ok(())
    }
}

impl Application for Gallery {
    fn initialize_preferences(&mut self, preferences: SystemPreferences) -> AppResult {
        self.tree.set_system_preferences(preferences)?;
        self.sync_appearance()
    }

    fn event(
        &mut self,
        event: &WindowEvent,
        scheduler: &mut Scheduler,
        _: &WindowWaker,
    ) -> AppResult {
        self.handle(event, scheduler)?;
        #[cfg(all(target_os = "macos", feature = "native-smoke"))]
        if let Some(observer) = &self.native_observer {
            observer.record(self, event)?;
        }
        Ok(())
    }

    #[cfg(all(target_os = "macos", feature = "native-smoke"))]
    fn frame_submitted(&mut self, frame: oxiview_window::FrameSubmission) {
        if let Some(observer) = &self.native_observer {
            observer.record_submission(frame);
        }
    }

    fn flush_platform(&mut self, commands: &mut Vec<PlatformCommand>) -> AppResult {
        let input = self.tree.focused_text_input_snapshot(self.viewport)?;
        if input != self.published_input {
            commands.push(PlatformCommand::TextInput(input.clone()));
            self.published_input = input;
        }
        Ok(())
    }

    fn paint(&mut self, _: FrameTiming, size: PhysicalSize, scale: f64) -> AppResult<PaintedScene> {
        let previous = self.viewport;
        self.resize(size, scale)?;
        self.sync_layout(self.viewport != previous)?;
        Ok(self.tree.paint(self.viewport, scale)?)
    }
}

impl Gallery {
    fn handle(&mut self, event: &WindowEvent, scheduler: &mut Scheduler) -> AppResult {
        let previous = self.viewport;
        match event {
            WindowEvent::Resized {
                physical_size,
                scale_factor,
                predicted_presentation_timestamp,
                ..
            } => {
                self.resize(*physical_size, *scale_factor)?;
                self.now = self.now.max(*predicted_presentation_timestamp);
            }
            WindowEvent::Frame {
                predicted_presentation_timestamp,
                ..
            } => {
                self.now = self.now.max(*predicted_presentation_timestamp);
            }
            WindowEvent::ScaleFactorChanged { scale_factor } => {
                self.resize(self.physical_size, *scale_factor)?;
            }
            WindowEvent::Key { timestamp, .. }
            | WindowEvent::PointerButton { timestamp, .. }
            | WindowEvent::PointerMoved { timestamp, .. }
            | WindowEvent::ActivationChanged { timestamp, .. } => {
                self.now = self.now.max(*timestamp);
            }
            WindowEvent::TextInput(input) => {
                self.now = self.now.max(input.timestamp);
                // Obsolete native callbacks may arrive after focus or the input revision changed.
                if let Err(EditorInputError::Ui(error)) = self
                    .tree
                    .apply_text_input_event(input.clone(), self.viewport)
                {
                    return Err(error.into());
                }
            }
            _ => {}
        }

        self.tree.dispatch(event, self.viewport, |_, _, _| {})?;
        if matches!(event, WindowEvent::Destroyed) {
            scheduler.cancel_timed_request();
            return Ok(());
        }
        if matches!(event, WindowEvent::PreferencesChanged { .. }) {
            self.sync_appearance()?;
        }
        self.validate()?;
        while let Some(intent) = self.intents.next() {
            self.perform(intent)?;
        }
        self.sync_layout(self.viewport != previous)?;
        let (_, deadline) = self.tree.advance_editor_caret(self.now)?;
        scheduler.cancel_timed_request();
        if let Some(at) = deadline {
            scheduler.request_at(at);
        }
        // The retained tree tracks visual changes, including caret blinks.
        // A scrollbar intent at a clamped offset can leave the tree unchanged.
        scheduler.set_ui_frame_demand(self.tree.frame_demand());
        Ok(())
    }
}
