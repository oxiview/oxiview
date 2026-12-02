//! Retained workbench layout, with a clear rail over the native sidebar material.

use crate::app::{Action, Actions, Attachment, FileSource, ProjectState, app_error};
#[cfg(test)]
use oxiview::desktop::{SystemPreferences, WindowEvent};
use oxiview::{
    NodeId, Point, Rect, Size, UiTree, View,
    desktop::{PointerButton, TitleBarStyle, WindowChrome, WindowMaterial},
    input::{NodeSemantics, PointerEventKind, SemanticRole},
    node,
    style::{
        Alignment, ContentAlignment, Edges, FlexDirection, LayoutPatch, LayoutStyle, Length,
        Overflow, Style, StylePatch, Theme, linear::TypeRole,
    },
    text::{TextStyle, linear_text_style},
    widgets::controls::Button,
    window::{Error, Primitive, RgbaImage},
};
use std::{cell::Cell, path::PathBuf, rc::Rc};

mod rail;
mod workspace;

const INK: &str = "workbench-text";
const SECONDARY: &str = "workbench-text-secondary";
const MUTED: &str = "workbench-text-muted";
const PANEL: &str = "workbench-panel";
const WORKSPACE: &str = "workbench-workspace";
// Keep the full two-line drag target available at the compact list density.
const ROW_HEIGHT: f64 = 48.;
const DRAG_THRESHOLD: f64 = 6.;
const PREVIEW: Size = Size::new(56., 32.);

#[derive(Default)]
struct Slot(Rc<Cell<Option<NodeId>>>);

impl Slot {
    fn mount(&self, view: View) -> View {
        let id = self.0.clone();
        view.on_mount(move |node| id.set(Some(node)))
    }

    fn id(&self) -> Result<NodeId, Error> {
        self.0
            .get()
            .ok_or_else(|| app_error("Workbench view did not mount"))
    }
}

#[derive(Default)]
struct Slots {
    rail: Slot,
    workspace_content: Slot,
    folder: Slot,
    rail_stack: Slot,
    material: Slot,
    title_bar: Slot,
    status: Slot,
    files: Slot,
    count: Slot,
    empty_files: Slot,
    preview: Slot,
    preview_label: Slot,
    preview_size: Slot,
    pasted_text: Slot,
    dropped_text: Slot,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Backdrop {
    Native,
    Headless,
}

pub(super) struct WorkbenchView {
    backdrop: Backdrop,
    slots: Slots,
    attach: Button,
    first_file: Option<NodeId>,
    dragged_file: Rc<Cell<Option<PathBuf>>>,
    shown_files: usize,
    shown_preview: Option<RgbaImage>,
    chrome: WindowChrome,
}

impl WorkbenchView {
    pub(super) fn mount(
        tree: &mut UiTree,
        state: &ProjectState,
        actions: &Actions,
        backdrop: Backdrop,
    ) -> Result<Self, Error> {
        tree.set_theme(Theme::from_toml(include_str!("theme.toml")).map_err(app_error)?)?;
        tree.text_system()
            .borrow_mut()
            .register_font(
                include_bytes!("../../../crates/oxiview-text/tests/fonts/NotoSans.ttf").to_vec(),
            )
            .map_err(app_error)?;
        let mut ui = Self {
            backdrop,
            slots: Slots::default(),
            attach: Button::default(),
            first_file: None,
            dragged_file: Rc::default(),
            shown_files: 0,
            shown_preview: None,
            chrome: state.chrome,
        };
        tree.set_style(tree.root(), root_style())?;
        rail::bind_new_window(tree, actions)?;
        tree.mount(tree.root(), ui.rail(state, actions))?;
        tree.mount(tree.root(), ui.workspace(state, actions))?;
        ui.apply_chrome(tree)?;
        tree.set_scroll_content_extent(ui.slots.files.id()?, Size::new(0., 0.))?;
        ui.sync(tree, state)?;
        Ok(ui)
    }

    pub(super) fn sync(&mut self, tree: &mut UiTree, state: &ProjectState) -> Result<(), Error> {
        if state.chrome != self.chrome {
            self.chrome = state.chrome;
            self.apply_chrome(tree)?;
        }
        let slots = &self.slots;
        let material = match state.chrome.material {
            WindowMaterial::Opaque => "Opaque",
            WindowMaterial::Sidebar => "Sidebar",
        };
        let title_bar = match state.chrome.title_bar {
            TitleBarStyle::System => "System",
            TitleBarStyle::Extended => "Extended",
        };
        tree.set_text(slots.material.id()?, material)?;
        tree.set_text(slots.title_bar.id()?, title_bar)?;
        let folder = state.folder.as_ref().map_or_else(
            || "No folder selected".into(),
            |path| path.to_string_lossy().into_owned(),
        );
        tree.set_text(slots.folder.id()?, folder)?;
        tree.set_text(slots.status.id()?, &state.status)?;
        tree.set_text(
            slots.pasted_text.id()?,
            text_excerpt(
                "Pasted",
                state.pasted_text.as_deref(),
                "Nothing pasted yet.",
            ),
        )?;
        tree.set_text(
            slots.dropped_text.id()?,
            text_excerpt(
                "Dropped",
                state.dropped_text.as_deref(),
                "No text received yet.",
            ),
        )?;
        let image = &state.image().image;
        let origin = if state.pasted_png.is_some() {
            "Clipboard PNG"
        } else {
            "Project PNG"
        };
        tree.set_text(slots.preview_label.id()?, origin)?;
        tree.set_text(
            slots.preview_size.id()?,
            format!("{} × {} px", image.width(), image.height()),
        )?;
        if self.shown_preview.as_ref() != Some(image) {
            tree.set_content(slots.preview.id()?, vec![paint_preview(image)])?;
            self.shown_preview = Some(image.clone());
        }
        let count = state.attachments.len();
        tree.set_text(
            slots.count.id()?,
            if count == 1 {
                "1 file".into()
            } else {
                format!("{count} files")
            },
        )?;
        if self.shown_files < count {
            if self.shown_files == 0 {
                tree.remove(slots.empty_files.id()?)?;
            }
            let list = slots.files.id()?;
            for entry in &state.attachments[self.shown_files..] {
                let row = file_row(entry, self.first_file.is_none(), self.dragged_file.clone());
                let id = tree.mount(list, row)?;
                self.first_file.get_or_insert(id);
            }
            tree.set_scroll_content_extent(list, Size::new(0., ROW_HEIGHT * count as f64))?;
            self.shown_files = count;
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn initialize_preferences(
        &mut self,
        tree: &mut UiTree,
        preferences: SystemPreferences,
    ) -> Result<(), Error> {
        tree.set_system_preferences(preferences)?;
        self.apply_chrome(tree)?;
        Ok(())
    }

    pub(super) fn apply_chrome(&mut self, tree: &mut UiTree) -> Result<bool, Error> {
        let (rail_top, workspace_top) = match self.chrome.title_bar {
            TitleBarStyle::Extended => (38., 26.),
            TitleBarStyle::System => (16., 24.),
        };
        let role = if self.backdrop == Backdrop::Headless
            || self.chrome.material == WindowMaterial::Opaque
        {
            "workbench-painted-rail"
        } else {
            "workbench-rail"
        };
        let changed = tree.set_theme_variant(self.slots.rail.id()?, "workbench-rail", role)?;
        let stack = Style {
            layout: LayoutStyle {
                padding: Edges {
                    top: px(rail_top),
                    ..Edges::all(px(0.))
                },
                ..column(0., 16., fixed())
            },
            ..Default::default()
        };
        let workspace = Style {
            layout: LayoutStyle {
                padding: Edges {
                    top: px(workspace_top),
                    bottom: px(16.),
                    ..padding(22., 0.)
                },
                ..column(0., 14., fill())
            },
            ..Default::default()
        };
        let changed = tree.set_style(self.slots.rail_stack.id()?, stack)? || changed;
        Ok(tree.set_style(self.slots.workspace_content.id()?, workspace)? || changed)
    }

    #[cfg(test)]
    pub(super) fn dispatch(
        &mut self,
        tree: &mut UiTree,
        event: &WindowEvent,
        viewport: Size,
    ) -> Result<bool, Error> {
        let mut changed = tree.dispatch(event, viewport, |_, _, _| {})?.changed;
        if matches!(event, WindowEvent::PreferencesChanged { .. }) {
            changed |= self.apply_chrome(tree)?;
        }
        Ok(changed)
    }

    pub(super) fn attach_button_center(&self, tree: &UiTree) -> Result<Point, Error> {
        let id = self
            .attach
            .node()
            .ok_or_else(|| app_error("Attach Files button did not mount"))?;
        node_center(tree, id)
    }

    pub(super) fn first_file_center(&self, tree: &UiTree) -> Result<Option<Point>, Error> {
        self.first_file.map(|id| node_center(tree, id)).transpose()
    }

    pub(super) fn take_dragged_file(&self) -> Option<PathBuf> {
        self.dragged_file.take()
    }
}

fn node_center(tree: &UiTree, id: NodeId) -> Result<Point, Error> {
    let [left, top, right, bottom] = tree.bounds(id)?.edges();
    Ok(Point::new(left.midpoint(right), top.midpoint(bottom)))
}

fn root_style() -> Style {
    Style {
        layout: LayoutStyle {
            width: Length::Percent(1.),
            height: Length::Percent(1.),
            padding: Edges::all(px(0.)),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn file_row(entry: &Attachment, first: bool, dragged_file: Rc<Cell<Option<PathBuf>>>) -> View {
    let path = entry.path.to_string_lossy();
    let name = entry
        .path
        .file_name()
        .map_or_else(|| path.clone(), |value| value.to_string_lossy());
    let source = match entry.source {
        FileSource::Attached => "Attached",
        FileSource::Dropped => "Dropped",
    };
    let file = entry.path.clone();
    let mut origin = None::<Point>;
    panel(
        column(
            6.,
            1.,
            LayoutStyle {
                height: px(ROW_HEIGHT),
                ..fixed()
            },
        ),
        if first {
            "workbench-first-file"
        } else {
            "workbench-file"
        },
    )
    .style_patch(StylePatch {
        overflow: Some(Overflow::Clip),
        ..Default::default()
    })
    .semantics(NodeSemantics::new(
        SemanticRole::Label,
        format!("{source} · {path}"),
    ))
    .on_pointer(move |event, tree, commands| {
        let row = event.current_target;
        let primary = event.button == Some(PointerButton::Primary);
        match event.kind {
            PointerEventKind::Down if primary && tree.capture_holder().is_none() => {
                origin = Some(event.position);
                commands.capture(row);
            }
            PointerEventKind::Move
                if event.buttons & 1 != 0 && tree.capture_holder() == Some(row) =>
            {
                if let Some(start) = origin
                    && (event.position.x() - start.x()).hypot(event.position.y() - start.y())
                        >= DRAG_THRESHOLD
                {
                    origin = None;
                    dragged_file.set(Some(file.clone()));
                }
            }
            PointerEventKind::Up if primary => {
                origin = None;
                if tree.capture_holder() == Some(row) {
                    commands.release_capture(row);
                }
            }
            PointerEventKind::Cancel => origin = None,
            _ => {}
        }
    })
    .child(file_label(name.into_owned(), TypeRole::TitleSm, INK))
    .child(file_label(
        format!("{source} · Drag to export"),
        TypeRole::CaptionXs,
        SECONDARY,
    ))
}

fn file_label(value: String, typography: TypeRole, role: &str) -> View {
    label(value, typography, role).style_patch(StylePatch {
        layout: LayoutPatch {
            max_height: Some(px(typography.metrics().line_height)),
            ..Default::default()
        },
        overflow: Some(Overflow::Clip),
        ..Default::default()
    })
}

fn paint_preview(image: &RgbaImage) -> Primitive {
    let width = f64::from(image.width());
    let height = f64::from(image.height());
    let scale = (PREVIEW.width() / width).min(PREVIEW.height() / height);
    let size = Size::new(width * scale, height * scale);
    let origin = Point::new(
        (PREVIEW.width() - size.width()) / 2.,
        (PREVIEW.height() - size.height()) / 2.,
    );
    Primitive::Image(Rect::from_origin_size(origin, size), image.clone())
}

fn text_excerpt(source: &str, value: Option<&str>, placeholder: &str) -> String {
    let Some(value) = value else {
        return placeholder.into();
    };
    let mut chars = value.chars();
    let mut excerpt: String = chars
        .by_ref()
        .take(105)
        .map(|char| if char.is_whitespace() { ' ' } else { char })
        .collect();
    if chars.next().is_some() {
        excerpt.push('…');
    }
    if excerpt.trim().is_empty() {
        format!("{source}: (empty text)")
    } else {
        format!("{source}: “{excerpt}”")
    }
}

fn excerpt() -> View {
    oxiview::text("", typeface(TypeRole::BodySm))
        .theme_type(SECONDARY)
        .style(Style {
            layout: LayoutStyle {
                min_height: px(18.),
                max_height: px(54.),
                ..fixed()
            },
            overflow: Overflow::Clip,
            hit_test: false,
            ..Default::default()
        })
}

fn button(actions: &Actions, button: &Button, action: Action) -> View {
    let actions = actions.clone();
    let activate = move || actions.borrow_mut().push_back(action);
    let font = typeface(TypeRole::LabelLg);
    match action {
        Action::AttachFiles => button.primary_view(action.label(), font, activate),
        _ => button.view(action.label(), font, activate),
    }
}

fn label(value: impl Into<String>, typography: TypeRole, role: &str) -> View {
    oxiview::text(value, typeface(typography))
        .theme_type(role)
        .style(Style {
            layout: fixed(),
            hit_test: false,
            ..Default::default()
        })
}

fn typeface(role: TypeRole) -> TextStyle {
    let mut style = linear_text_style(role, TextStyle::default().color);
    if let Some(family) = &mut style.family {
        family.push_str(", \"Noto Sans\"");
    }
    style
}

fn px(value: f64) -> Length {
    Length::Points(value)
}

fn fixed() -> LayoutStyle {
    LayoutStyle {
        flex_shrink: 0.,
        ..Default::default()
    }
}

fn fill() -> LayoutStyle {
    LayoutStyle {
        flex_grow: 1.,
        flex_basis: px(0.),
        min_height: px(0.),
        min_width: px(0.),
        ..Default::default()
    }
}

fn column(padding: f64, gap: f64, layout: LayoutStyle) -> LayoutStyle {
    LayoutStyle {
        flex_direction: FlexDirection::Column,
        padding: Edges::all(px(padding)),
        row_gap: px(gap),
        ..layout
    }
}

fn panel(layout: LayoutStyle, role: &str) -> View {
    node().theme_type(role).style_patch(StylePatch {
        layout: layout.into(),
        ..Default::default()
    })
}

fn group(layout: LayoutStyle) -> View {
    node().style(Style {
        layout,
        ..Default::default()
    })
}

fn padding(horizontal: f64, vertical: f64) -> Edges<Length> {
    Edges {
        left: px(horizontal),
        right: px(horizontal),
        top: px(vertical),
        bottom: px(vertical),
    }
}

fn row(gap: f64) -> LayoutStyle {
    LayoutStyle {
        align_items: Alignment::Center,
        column_gap: px(gap),
        ..fixed()
    }
}

fn card(layout: LayoutStyle) -> View {
    panel(
        column(
            14.,
            8.,
            LayoutStyle {
                border_width: Edges::all(1.),
                ..layout
            },
        ),
        PANEL,
    )
    .style_patch(StylePatch {
        overflow: Some(Overflow::Clip),
        ..Default::default()
    })
}
