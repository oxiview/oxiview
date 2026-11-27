//! Retained workbench layout, with a clear rail over the native sidebar material.

use crate::app::{Action, Actions, Attachment, FileSource, ProjectState, app_error};
use oxiview_base::{Point, Rect, RgbaImage, Size};
use oxiview_core::{
    NodeId, PointerEventKind, TextStyle, TextSystem, UiTree, View, linear_text_style, node, text,
};
use oxiview_platform::{
    PhysicalSize, PointerButton, SystemPreferences, TitleBarStyle, WindowChrome, WindowEvent,
    WindowMaterial,
};
use oxiview_scene::Primitive;
use oxiview_style::{
    Alignment, Edges, FlexDirection, FlexWrap, LayoutPatch, LayoutStyle, Length, Overflow, Style,
    StylePatch, Theme, linear::TypeRole,
};
use oxiview_widgets::controls::{Button, install_theme};
use oxiview_window::{Error, PaintedScene};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
};

const INK: &str = "workbench-text";
const MUTED: &str = "workbench-text-secondary";
const PANEL: &str = "workbench-panel";
const WORKSPACE: &str = "workbench-workspace";
// Fits a TitleSm filename, two BodySm metadata lines, and the row spacing.
const ROW_HEIGHT: f64 = 64.;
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
        tree.set_theme(Theme::from_toml(include_str!("theme.toml")).map_err(app_error)?)?;
        install_theme(&mut tree)?;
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
        let rail = ui.rail(actions);
        let workspace = ui.workspace(state, actions);
        ui.tree.mount(ui.tree.root(), rail)?;
        ui.tree.mount(ui.tree.root(), workspace)?;
        ui.apply_chrome()?;
        ui.tree
            .set_scroll_content_extent(ui.slots.files.id()?, Size::new(0., 0.))?;
        ui.sync(state)?;
        Ok(ui)
    }

    fn rail(&self, actions: &Actions) -> View {
        self.slots.rail.mount(
            node()
                .style(rail_style())
                .child(
                    card(12., 8.)
                        .child(label(
                            &self.text,
                            "Desktop Workbench",
                            TypeRole::TitleSm,
                            INK,
                        ))
                        .child(label(
                            &self.text,
                            "Project workspace",
                            TypeRole::LabelSm,
                            MUTED,
                        )),
                )
                .child(button(
                    &self.text,
                    actions,
                    &Button::default(),
                    Action::NewWindow,
                ))
                .child(
                    card(12., 8.)
                        .child(label(
                            &self.text,
                            "Window appearance",
                            TypeRole::TitleSm,
                            INK,
                        ))
                        .child(self.slots.appearance.mount(label(
                            &self.text,
                            "",
                            TypeRole::LabelSm,
                            MUTED,
                        )))
                        .child(button(
                            &self.text,
                            actions,
                            &Button::default(),
                            Action::ToggleMaterial,
                        ))
                        .child(button(
                            &self.text,
                            actions,
                            &Button::default(),
                            Action::ToggleTitleBar,
                        )),
                ),
        )
    }

    fn workspace(&self, state: &ProjectState, actions: &Actions) -> View {
        panel(column(24., 12., fill()), WORKSPACE)
            .child(
                node()
                    .style(Style {
                        layout: column(0., 4., fixed()),
                        ..Default::default()
                    })
                    .child(label(
                        &self.text,
                        state.project.name(),
                        TypeRole::DisplayLg,
                        INK,
                    ))
                    .child(label(
                        &self.text,
                        state.project.note(),
                        TypeRole::BodyMd,
                        MUTED,
                    )),
            )
            .child(
                card(12., 4.)
                    .child(label(
                        &self.text,
                        "Project folder",
                        TypeRole::LabelSm,
                        MUTED,
                    ))
                    .child(
                        self.slots
                            .folder
                            .mount(label(&self.text, "", TypeRole::TitleSm, INK)),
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
                    ))
                    .child(button(
                        &self.text,
                        actions,
                        &self.attach,
                        Action::AttachFiles,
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
                    .child(self.files())
                    .child(self.clipboard(actions)),
            )
            .child(
                card(12., 0.).child(self.slots.status.mount(label(
                    &self.text,
                    "",
                    TypeRole::LabelSm,
                    MUTED,
                ))),
            )
    }

    fn files(&self) -> View {
        card_with(16., 8., fill())
            .child(label(
                &self.text,
                "Project files",
                TypeRole::HeadlineMd,
                INK,
            ))
            .child(label(
                &self.text,
                "Drop files or text anywhere in this window.",
                TypeRole::LabelSm,
                MUTED,
            ))
            .child(
                self.slots
                    .count
                    .mount(label(&self.text, "", TypeRole::LabelSm, MUTED)),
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
                            TypeRole::BodyMd,
                            MUTED,
                        ))),
                ),
            )
    }

    fn clipboard(&self, actions: &Actions) -> View {
        card_with(
            16.,
            8.,
            LayoutStyle {
                width: Length::Percent(0.53),
                min_width: px(0.),
                ..fixed()
            },
        )
        .child(label(
            &self.text,
            "Clipboard & drops",
            TypeRole::HeadlineMd,
            INK,
        ))
        .child(
            node().style(button_row()).children(
                [
                    (Action::CopyText, 96.),
                    (Action::CopyPng, 96.),
                    (Action::Paste, 68.),
                ]
                .map(|(action, min_width)| {
                    button(&self.text, actions, &Button::default(), action).style_patch(
                        StylePatch {
                            layout: LayoutPatch {
                                min_width: Some(px(min_width)),
                                ..Default::default()
                            },
                            ..Default::default()
                        },
                    )
                }),
            ),
        )
        .child(
            panel(
                LayoutStyle {
                    column_gap: px(8.),
                    align_items: Alignment::Center,
                    ..fixed()
                },
                "workbench-preview",
            )
            .child(self.slots.preview.mount(panel(
                LayoutStyle {
                    width: px(PREVIEW.width()),
                    height: px(PREVIEW.height()),
                    ..fixed()
                },
                "workbench-preview-mat",
            )))
            .child(self.slots.preview_label.mount(label(
                &self.text,
                "",
                TypeRole::LabelSm,
                INK,
            ))),
        )
        .child(
            node()
                .style(Style {
                    layout: column(0., 2., fixed()),
                    ..Default::default()
                })
                .child(label(&self.text, "Pasted text", TypeRole::LabelSm, MUTED))
                .child(self.slots.pasted_text.mount(excerpt(&self.text))),
        )
        .child(
            node()
                .style(Style {
                    layout: column(0., 2., fixed()),
                    ..Default::default()
                })
                .child(label(&self.text, "Dropped text", TypeRole::LabelSm, MUTED))
                .child(self.slots.dropped_text.mount(excerpt(&self.text))),
        )
    }

    pub(super) fn sync(&mut self, state: &ProjectState) -> Result<(), Error> {
        if state.chrome != self.chrome {
            self.chrome = state.chrome;
            self.apply_chrome()?;
        }
        let slots = &self.slots;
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

    pub(super) fn initialize_preferences(
        &mut self,
        preferences: SystemPreferences,
    ) -> Result<(), Error> {
        self.tree.set_system_preferences(preferences)?;
        self.apply_chrome()?;
        Ok(())
    }

    fn apply_chrome(&mut self) -> Result<bool, Error> {
        let mut root = root_style(self.chrome);
        let mut rail = rail_style();
        if self.chrome.material == WindowMaterial::Opaque {
            root.background = self.tree.linear_palette().canvas;
            rail.background = root.background;
        }
        let changed = self.tree.set_style(self.tree.root(), root)?;
        Ok(self.tree.set_style(self.slots.rail.id()?, rail)? || changed)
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
        let mut changed = self
            .tree
            .dispatch(event, self.viewport, |_, _, _| {})?
            .changed;
        if matches!(event, WindowEvent::PreferencesChanged { .. }) {
            changed |= self.apply_chrome()?;
        }
        Ok(changed)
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
    Style {
        layout: LayoutStyle {
            width: Length::Percent(1.),
            height: Length::Percent(1.),
            padding: Edges {
                top: px(top),
                ..Edges::all(px(0.))
            },
            ..Default::default()
        },
        ..Default::default()
    }
}

fn rail_style() -> Style {
    Style {
        layout: column(
            16.,
            12.,
            LayoutStyle {
                width: px(208.),
                ..fixed()
            },
        ),
        ..Default::default()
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
    panel(
        column(
            4.,
            1.,
            LayoutStyle {
                height: px(ROW_HEIGHT),
                ..fixed()
            },
        ),
        "workbench-file",
    )
    .style_patch(StylePatch {
        overflow: Some(Overflow::Clip),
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
    .child(file_label(
        system,
        name.into_owned(),
        TypeRole::TitleSm,
        INK,
        1,
    ))
    .child(file_label(
        system,
        format!("{source} · {path}"),
        TypeRole::BodySm,
        MUTED,
        2,
    ))
}

fn file_label(system: &Text, value: String, typography: TypeRole, role: &str, lines: u32) -> View {
    label(system, value, typography, role).style_patch(StylePatch {
        layout: LayoutPatch {
            max_height: Some(px(typography.metrics().line_height * f64::from(lines))),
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
    text(system.clone(), "", typeface(TypeRole::BodySm))
        .theme_type(INK)
        .style(Style {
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

fn button(system: &Text, actions: &Actions, button: &Button, action: Action) -> View {
    let actions = actions.clone();
    let activate = move || actions.borrow_mut().push_back(action);
    let font = typeface(TypeRole::LabelLg);
    match action {
        Action::AttachFiles => button.primary_view(system.clone(), action.label(), font, activate),
        _ => button.view(system.clone(), action.label(), font, activate),
    }
}

fn button_row() -> Style {
    Style {
        layout: LayoutStyle {
            flex_wrap: FlexWrap::Wrap,
            column_gap: px(8.),
            row_gap: px(8.),
            ..fixed()
        },
        ..Default::default()
    }
}

fn label(system: &Text, value: impl Into<String>, typography: TypeRole, role: &str) -> View {
    text(system.clone(), value, typeface(typography))
        .theme_type(role)
        .style(Style {
            layout: fixed(),
            hit_test: false,
            ..Default::default()
        })
}

fn typeface(role: TypeRole) -> TextStyle {
    let mut style = linear_text_style(role, TextStyle::default().color);
    if cfg!(test)
        && let Some(family) = &mut style.family
    {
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

fn card(padding: f64, gap: f64) -> View {
    card_with(padding, gap, fixed())
}

fn card_with(padding: f64, gap: f64, layout: LayoutStyle) -> View {
    panel(
        column(
            padding,
            gap,
            LayoutStyle {
                border_width: 1.,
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
