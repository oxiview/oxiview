//! Retained workbench layout, with a clear rail over the native sidebar material.

use crate::app::{Action, Actions, Attachment, FileSource, ProjectState, app_error};
use oxiview_base::{Color, CornerRadii, Point, Rect, RgbaImage, Size};
use oxiview_core::{
    Error, NodeId, PaintedScene, PointerEventKind, TextStyle, TextSystem, UiTree, View, node, text,
};
use oxiview_platform::{
    PhysicalSize, PointerButton, TitleBarStyle, WindowChrome, WindowEvent, WindowMaterial,
};
use oxiview_scene::Primitive;
use oxiview_style::{
    Alignment, Edges, FlexDirection, FlexWrap, LayoutStyle, Length, Overflow, Style, Theme,
};
use oxiview_widgets::controls::{Button, CONTROL_THEME};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
};

const PAPER: u32 = 0xf7f6f1;
const RAIL: u32 = 0xe6ede8;
const INK: u32 = 0x20302c;
const MUTED: u32 = 0x53645d;
const LINE: u32 = 0xdbe2db;
const WHITE: u32 = 0xffffff;
const ROW_HEIGHT: f64 = 49.;
const DRAG_THRESHOLD: f64 = 6.;
const PREVIEW: Size = Size::new(116., 58.);

type Text = Rc<RefCell<TextSystem>>;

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
    folder: Slot,
    appearance: Slot,
    status: Slot,
    files: Slot,
    count: Slot,
    empty_files: Slot,
    preview: Slot,
    preview_label: Slot,
    pasted_text: Slot,
    dropped_text: Slot,
}

pub(super) struct WorkbenchView {
    pub(super) tree: UiTree,
    viewport: Size,
    text: Text,
    slots: Slots,
    attach: Button,
    first_file: Option<NodeId>,
    dragged_file: Rc<Cell<Option<PathBuf>>>,
    shown_files: usize,
    shown_preview: Option<RgbaImage>,
    chrome: WindowChrome,
}

impl WorkbenchView {
    pub(super) fn new(state: &ProjectState, actions: &Actions) -> Result<Self, Error> {
        Self::with_text(state, actions, TextSystem::new())
    }

    pub(super) fn with_text(
        state: &ProjectState,
        actions: &Actions,
        mut system: TextSystem,
    ) -> Result<Self, Error> {
        system
            .register_font(
                include_bytes!("../../../crates/oxiview-text/tests/fonts/NotoSans.ttf").to_vec(),
            )
            .map_err(app_error)?;
        let mut tree = UiTree::new()?;
        tree.set_theme(Theme::from_toml(CONTROL_THEME).map_err(app_error)?)?;
        tree.set_style(tree.root(), root_style(state.chrome))?;
        let mut ui = Self {
            tree,
            viewport: state.project.window_size(),
            text: Rc::new(RefCell::new(system)),
            slots: Slots::default(),
            attach: Button::default(),
            first_file: None,
            dragged_file: Rc::default(),
            shown_files: 0,
            shown_preview: None,
            chrome: state.chrome,
        };
        let palette = state.project.palette();
        let accent = u32::from_be_bytes([0, palette[0][0], palette[0][1], palette[0][2]]);
        let rail = ui.rail(state, actions, accent);
        let workspace = ui.workspace(state, actions, accent);
        ui.tree.mount(ui.tree.root(), rail)?;
        ui.tree.mount(ui.tree.root(), workspace)?;
        ui.tree
            .set_scroll_content_extent(ui.slots.files.id()?, Size::new(0., 0.))?;
        ui.sync(state)?;
        Ok(ui)
    }

    fn rail(&self, state: &ProjectState, actions: &Actions, accent: u32) -> View {
        self.slots.rail.mount(
            node()
                .style(rail_style(state.chrome))
                .child(
                    node()
                        .style(card(12., 9., WHITE))
                        .child(label(&self.text, "Desktop Workbench", 16., 750, accent))
                        .child(label(&self.text, "Project workspace", 12., 500, MUTED)),
                )
                .child(button(
                    &self.text,
                    actions,
                    &Button::default(),
                    Action::NewWindow,
                    accent,
                ))
                .child(
                    node()
                        .style(card(12., 7., WHITE))
                        .child(label(&self.text, "Window appearance", 13., 720, INK))
                        .child(
                            self.slots
                                .appearance
                                .mount(label(&self.text, "", 12., 500, MUTED)),
                        )
                        .child(button(
                            &self.text,
                            actions,
                            &Button::default(),
                            Action::ToggleMaterial,
                            accent,
                        ))
                        .child(button(
                            &self.text,
                            actions,
                            &Button::default(),
                            Action::ToggleTitleBar,
                            accent,
                        )),
                ),
        )
    }

    fn workspace(&self, state: &ProjectState, actions: &Actions, accent: u32) -> View {
        node()
            .style(panel(column(24., 12., fill()), PAPER))
            .child(
                node()
                    .style(Style {
                        layout: column(0., 4., fixed()),
                        ..Default::default()
                    })
                    .child(label(&self.text, state.project.name(), 36., 760, INK))
                    .child(label(&self.text, state.project.note(), 13., 460, MUTED)),
            )
            .child(
                node()
                    .style(card(12., 4., WHITE))
                    .child(label(&self.text, "Project folder", 12., 720, accent))
                    .child(
                        self.slots
                            .folder
                            .mount(label(&self.text, "", 13., 525, INK)),
                    ),
            )
            .child(
                node()
                    .style(button_row())
                    .child(button(
                        &self.text,
                        actions,
                        &Button::default(),
                        Action::ChooseFolder,
                        accent,
                    ))
                    .child(button(
                        &self.text,
                        actions,
                        &self.attach,
                        Action::AttachFiles,
                        accent,
                    )),
            )
            .child(
                node()
                    .style(Style {
                        layout: LayoutStyle {
                            column_gap: px(12.),
                            ..fill()
                        },
                        ..Default::default()
                    })
                    .child(self.files(accent))
                    .child(self.clipboard(actions, accent)),
            )
            .child(
                node()
                    .style(panel(
                        LayoutStyle {
                            border_width: 1.,
                            ..column(12., 0., fixed())
                        },
                        WHITE,
                    ))
                    .child(
                        self.slots
                            .status
                            .mount(label(&self.text, "", 12., 550, accent)),
                    ),
            )
    }

    fn files(&self, accent: u32) -> View {
        node()
            .style(card_with(14., 8., WHITE, fill()))
            .child(label(&self.text, "Project files", 18., 730, INK))
            .child(label(
                &self.text,
                "Drop files or text anywhere in this window.",
                12.,
                500,
                MUTED,
            ))
            .child(
                self.slots
                    .count
                    .mount(label(&self.text, "", 12., 670, accent)),
            )
            .child(
                self.slots.files.mount(
                    node()
                        .style(Style {
                            layout: column(0., 0., fill()),
                            ..Default::default()
                        })
                        .child(self.slots.empty_files.mount(label(
                            &self.text,
                            "No files collected yet.",
                            13.,
                            450,
                            MUTED,
                        ))),
                ),
            )
    }

    fn clipboard(&self, actions: &Actions, accent: u32) -> View {
        node()
            .style(card_with(
                14.,
                9.,
                WHITE,
                LayoutStyle {
                    width: Length::Percent(0.53),
                    min_width: px(0.),
                    ..fixed()
                },
            ))
            .child(label(&self.text, "Clipboard & drops", 18., 730, INK))
            .child(
                node().style(button_row()).children(
                    [Action::CopyText, Action::CopyPng, Action::Paste].map(|action| {
                        button(&self.text, actions, &Button::default(), action, accent)
                    }),
                ),
            )
            .child(
                node()
                    .style(panel(
                        LayoutStyle {
                            column_gap: px(9.),
                            align_items: Alignment::Center,
                            ..fixed()
                        },
                        0xf1f4ee,
                    ))
                    .child(self.slots.preview.mount(node().style(panel(
                        LayoutStyle {
                            width: px(PREVIEW.width()),
                            height: px(PREVIEW.height()),
                            ..fixed()
                        },
                        0xdce5dc,
                    ))))
                    .child(
                        self.slots
                            .preview_label
                            .mount(label(&self.text, "", 12., 640, INK)),
                    ),
            )
            .child(
                node()
                    .style(Style {
                        layout: column(0., 2., fixed()),
                        ..Default::default()
                    })
                    .child(label(&self.text, "Pasted text", 12., 720, accent))
                    .child(self.slots.pasted_text.mount(excerpt(&self.text))),
            )
            .child(
                node()
                    .style(Style {
                        layout: column(0., 2., fixed()),
                        ..Default::default()
                    })
                    .child(label(&self.text, "Dropped text", 12., 720, accent))
                    .child(self.slots.dropped_text.mount(excerpt(&self.text))),
            )
    }

    pub(super) fn sync(&mut self, state: &ProjectState) -> Result<(), Error> {
        let slots = &self.slots;
        if state.chrome != self.chrome {
            self.tree
                .set_style(self.tree.root(), root_style(state.chrome))?;
            self.tree
                .set_style(slots.rail.id()?, rail_style(state.chrome))?;
            self.chrome = state.chrome;
        }
        let material = match state.chrome.material {
            WindowMaterial::Opaque => "Opaque material",
            WindowMaterial::Sidebar => "Sidebar material",
        };
        let title_bar = match state.chrome.title_bar {
            TitleBarStyle::System => "System title bar",
            TitleBarStyle::Extended => "Extended title bar",
        };
        self.tree
            .set_text(slots.appearance.id()?, format!("{material}\n{title_bar}"))?;
        let folder = state.folder.as_ref().map_or_else(
            || "No folder selected".into(),
            |path| path.to_string_lossy().into_owned(),
        );
        self.tree.set_text(slots.folder.id()?, folder)?;
        self.tree.set_text(slots.status.id()?, &state.status)?;
        self.tree.set_text(
            slots.pasted_text.id()?,
            text_excerpt(state.pasted_text.as_deref(), "Nothing pasted yet."),
        )?;
        self.tree.set_text(
            slots.dropped_text.id()?,
            text_excerpt(state.dropped_text.as_deref(), "No text received yet."),
        )?;
        let image = &state.image().image;
        let origin = if state.pasted_png.is_some() {
            "Clipboard PNG"
        } else {
            "Project PNG"
        };
        self.tree.set_text(
            slots.preview_label.id()?,
            format!("{origin}\n{} × {} px", image.width(), image.height()),
        )?;
        if self.shown_preview.as_ref() != Some(image) {
            self.tree
                .set_content(slots.preview.id()?, vec![paint_preview(image)])?;
            self.shown_preview = Some(image.clone());
        }
        let count = state.attachments.len();
        self.tree.set_text(
            slots.count.id()?,
            if count == 1 {
                "1 file".into()
            } else {
                format!("{count} files")
            },
        )?;
        if self.shown_files < count {
            if self.shown_files == 0 {
                self.tree.remove(slots.empty_files.id()?)?;
            }
            let list = slots.files.id()?;
            for entry in &state.attachments[self.shown_files..] {
                let row = file_row(&self.text, entry, self.dragged_file.clone());
                let id = self.tree.mount(list, row)?;
                self.first_file.get_or_insert(id);
            }
            self.tree
                .set_scroll_content_extent(list, Size::new(0., ROW_HEIGHT * count as f64))?;
            self.shown_files = count;
        }
        Ok(())
    }

    pub(super) fn dispatch(&mut self, event: &WindowEvent) -> Result<bool, Error> {
        if let WindowEvent::Resized {
            physical_size,
            scale_factor,
            ..
        } = *event
        {
            self.viewport = logical_size(physical_size, scale_factor);
        }
        Ok(self
            .tree
            .dispatch(event, self.viewport, |_, _, _| {})?
            .changed)
    }

    pub(super) fn paint(&mut self, size: PhysicalSize, scale: f64) -> Result<PaintedScene, Error> {
        self.viewport = logical_size(size, scale);
        Ok(self.tree.paint(self.viewport, scale)?)
    }

    pub(super) fn attach_button_center(&self) -> Result<Point, Error> {
        let id = self
            .attach
            .node()
            .ok_or_else(|| app_error("Attach Files button did not mount"))?;
        self.node_center(id)
    }

    pub(super) fn first_file_center(&self) -> Result<Option<Point>, Error> {
        self.first_file.map(|id| self.node_center(id)).transpose()
    }

    pub(super) fn take_dragged_file(&self) -> Option<PathBuf> {
        self.dragged_file.take()
    }

    fn node_center(&self, id: NodeId) -> Result<Point, Error> {
        let [left, top, right, bottom] = self.tree.bounds(id)?.edges();
        Ok(Point::new(left.midpoint(right), top.midpoint(bottom)))
    }
}

fn logical_size(size: PhysicalSize, scale: f64) -> Size {
    Size::new(
        f64::from(size.width) / scale,
        f64::from(size.height) / scale,
    )
}

fn root_style(chrome: WindowChrome) -> Style {
    let top = if chrome.title_bar == TitleBarStyle::Extended {
        34.
    } else {
        0.
    };
    let mut style = panel(
        LayoutStyle {
            width: Length::Percent(1.),
            height: Length::Percent(1.),
            padding: Edges {
                top: px(top),
                ..Edges::all(px(0.))
            },
            ..Default::default()
        },
        PAPER,
    );
    if chrome.material == WindowMaterial::Sidebar {
        style.background = Color::from_rgba8(0, 0, 0, 0);
    }
    style
}

fn rail_style(chrome: WindowChrome) -> Style {
    let layout = column(
        16.,
        10.,
        LayoutStyle {
            width: px(208.),
            ..fixed()
        },
    );
    match chrome.material {
        WindowMaterial::Opaque => panel(layout, RAIL),
        WindowMaterial::Sidebar => Style {
            layout,
            ..Default::default()
        },
    }
}

fn file_row(system: &Text, entry: &Attachment, dragged_file: Rc<Cell<Option<PathBuf>>>) -> View {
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
    node()
        .style(Style {
            layout: column(
                5.,
                1.,
                LayoutStyle {
                    height: px(ROW_HEIGHT),
                    ..fixed()
                },
            ),
            overflow: Overflow::Clip,
            ..Default::default()
        })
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
        .child(label(system, name.into_owned(), 13., 660, INK))
        .child(label(system, format!("{source} · {path}"), 11., 475, MUTED))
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

fn text_excerpt(value: Option<&str>, placeholder: &str) -> String {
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
        "(Empty text)".into()
    } else {
        excerpt
    }
}

fn excerpt(system: &Text) -> View {
    text(system.clone(), "", typeface(12., 480, INK)).style(Style {
        layout: LayoutStyle {
            min_height: px(18.),
            max_height: px(49.),
            ..fixed()
        },
        overflow: Overflow::Clip,
        hit_test: false,
        ..Default::default()
    })
}

fn button(system: &Text, actions: &Actions, button: &Button, action: Action, accent: u32) -> View {
    let actions = actions.clone();
    button.view(
        system.clone(),
        action.label(),
        typeface(12., 650, accent),
        move || {
            actions.borrow_mut().push_back(action);
        },
    )
}

fn button_row() -> Style {
    Style {
        layout: LayoutStyle {
            flex_wrap: FlexWrap::Wrap,
            column_gap: px(6.),
            row_gap: px(5.),
            ..fixed()
        },
        ..Default::default()
    }
}

fn label(system: &Text, value: impl Into<String>, size: f64, weight: u16, rgb: u32) -> View {
    text(system.clone(), value, typeface(size, weight, rgb)).style(Style {
        layout: fixed(),
        hit_test: false,
        ..Default::default()
    })
}

fn typeface(size: f64, weight: u16, rgb: u32) -> TextStyle {
    TextStyle {
        font_size: size,
        weight,
        color: color(rgb),
        family: Some("Noto Sans, system-ui".into()),
        ..Default::default()
    }
}

fn px(value: f64) -> Length {
    Length::Points(value)
}

fn color(rgb: u32) -> Color {
    let [_, red, green, blue] = rgb.to_be_bytes();
    Color::from_rgba8(red, green, blue, 255)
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

fn panel(layout: LayoutStyle, background: u32) -> Style {
    Style {
        layout,
        background: color(background),
        border_color: color(LINE),
        ..Default::default()
    }
}

fn card(padding: f64, gap: f64, background: u32) -> Style {
    card_with(padding, gap, background, fixed())
}

fn card_with(padding: f64, gap: f64, background: u32, layout: LayoutStyle) -> Style {
    Style {
        border_radii: CornerRadii::uniform(9.),
        overflow: Overflow::Clip,
        ..panel(
            column(
                padding,
                gap,
                LayoutStyle {
                    border_width: 1.,
                    ..layout
                },
            ),
            background,
        )
    }
}
