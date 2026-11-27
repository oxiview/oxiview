//! Retained workbench layout, with a clear rail over the native sidebar material.

use crate::app::{Action, Actions, Attachment, FileSource, ProjectState, app_error};
#[cfg(test)]
use oxiview::desktop::{SystemPreferences, WindowEvent};
use oxiview::{
    NodeId, Point, Rect, Size, UiTree, View,
    desktop::{PointerButton, TitleBarStyle, WindowChrome, WindowMaterial},
    input::PointerEventKind,
    node,
    style::{
        Alignment, Edges, FlexDirection, FlexWrap, LayoutPatch, LayoutStyle, Length, Overflow,
        Style, StylePatch, Theme, linear::TypeRole,
    },
    text::{TextStyle, linear_text_style},
    widgets::controls::Button,
    window::{Error, Primitive, RgbaImage},
};
use std::{cell::Cell, path::PathBuf, rc::Rc};

const INK: &str = "workbench-text";
const MUTED: &str = "workbench-text-secondary";
const PANEL: &str = "workbench-panel";
const WORKSPACE: &str = "workbench-workspace";
// Fits a TitleSm filename, two BodySm metadata lines, and the row spacing.
const ROW_HEIGHT: f64 = 64.;
const DRAG_THRESHOLD: f64 = 6.;
const PREVIEW: Size = Size::new(116., 58.);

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
    ) -> Result<Self, Error> {
        tree.set_theme(Theme::from_toml(include_str!("theme.toml")).map_err(app_error)?)?;
        tree.text_system()
            .borrow_mut()
            .register_font(
                include_bytes!("../../../crates/oxiview-text/tests/fonts/NotoSans.ttf").to_vec(),
            )
            .map_err(app_error)?;
        let mut ui = Self {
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
        tree.mount(tree.root(), rail)?;
        tree.mount(tree.root(), workspace)?;
        ui.apply_chrome(tree)?;
        tree.set_scroll_content_extent(ui.slots.files.id()?, Size::new(0., 0.))?;
        ui.sync(tree, state)?;
        Ok(ui)
    }

    fn rail(&self, actions: &Actions) -> View {
        self.slots.rail.mount(
            node()
                .style(rail_style())
                .child(
                    card(12., 8.)
                        .child(label("Desktop Workbench", TypeRole::TitleSm, INK))
                        .child(label("Project workspace", TypeRole::LabelSm, MUTED)),
                )
                .child(button(actions, &Button::default(), Action::NewWindow))
                .child(
                    card(12., 8.)
                        .child(label("Window appearance", TypeRole::TitleSm, INK))
                        .child(
                            self.slots
                                .appearance
                                .mount(label("", TypeRole::LabelSm, MUTED)),
                        )
                        .child(button(actions, &Button::default(), Action::ToggleMaterial))
                        .child(button(actions, &Button::default(), Action::ToggleTitleBar)),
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
                    .child(label(state.project.name(), TypeRole::DisplayLg, INK))
                    .child(label(state.project.note(), TypeRole::BodyMd, MUTED)),
            )
            .child(
                card(12., 4.)
                    .child(label("Project folder", TypeRole::LabelSm, MUTED))
                    .child(self.slots.folder.mount(label("", TypeRole::TitleSm, INK))),
            )
            .child(
                node()
                    .style(button_row())
                    .child(button(actions, &Button::default(), Action::ChooseFolder))
                    .child(button(actions, &self.attach, Action::AttachFiles)),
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
            .child(card(12., 0.).child(self.slots.status.mount(label(
                "",
                TypeRole::LabelSm,
                MUTED,
            ))))
    }

    fn files(&self) -> View {
        card_with(16., 8., fill())
            .child(label("Project files", TypeRole::HeadlineMd, INK))
            .child(label(
                "Drop files or text anywhere in this window.",
                TypeRole::LabelSm,
                MUTED,
            ))
            .child(self.slots.count.mount(label("", TypeRole::LabelSm, MUTED)))
            .child(
                self.slots.files.mount(
                    node()
                        .style(Style {
                            layout: column(0., 0., fill()),
                            ..Default::default()
                        })
                        .child(self.slots.empty_files.mount(label(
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
        .child(label("Clipboard & drops", TypeRole::HeadlineMd, INK))
        .child(
            node().style(button_row()).children(
                [
                    (Action::CopyText, 96.),
                    (Action::CopyPng, 96.),
                    (Action::Paste, 68.),
                ]
                .map(|(action, min_width)| {
                    button(actions, &Button::default(), action).style_patch(StylePatch {
                        layout: LayoutPatch {
                            min_width: Some(px(min_width)),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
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
            .child(
                self.slots
                    .preview_label
                    .mount(label("", TypeRole::LabelSm, INK)),
            ),
        )
        .child(
            node()
                .style(Style {
                    layout: column(0., 2., fixed()),
                    ..Default::default()
                })
                .child(label("Pasted text", TypeRole::LabelSm, MUTED))
                .child(self.slots.pasted_text.mount(excerpt())),
        )
        .child(
            node()
                .style(Style {
                    layout: column(0., 2., fixed()),
                    ..Default::default()
                })
                .child(label("Dropped text", TypeRole::LabelSm, MUTED))
                .child(self.slots.dropped_text.mount(excerpt())),
        )
    }

    pub(super) fn sync(&mut self, tree: &mut UiTree, state: &ProjectState) -> Result<(), Error> {
        if state.chrome != self.chrome {
            self.chrome = state.chrome;
            self.apply_chrome(tree)?;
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
        tree.set_text(slots.appearance.id()?, format!("{material}\n{title_bar}"))?;
        let folder = state.folder.as_ref().map_or_else(
            || "No folder selected".into(),
            |path| path.to_string_lossy().into_owned(),
        );
        tree.set_text(slots.folder.id()?, folder)?;
        tree.set_text(slots.status.id()?, &state.status)?;
        tree.set_text(
            slots.pasted_text.id()?,
            text_excerpt(state.pasted_text.as_deref(), "Nothing pasted yet."),
        )?;
        tree.set_text(
            slots.dropped_text.id()?,
            text_excerpt(state.dropped_text.as_deref(), "No text received yet."),
        )?;
        let image = &state.image().image;
        let origin = if state.pasted_png.is_some() {
            "Clipboard PNG"
        } else {
            "Project PNG"
        };
        tree.set_text(
            slots.preview_label.id()?,
            format!("{origin}\n{} × {} px", image.width(), image.height()),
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
                let row = file_row(entry, self.dragged_file.clone());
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
        let mut root = root_style(self.chrome);
        let mut rail = rail_style();
        if self.chrome.material == WindowMaterial::Opaque {
            root.background = tree.linear_palette().canvas;
            rail.background = root.background;
        }
        let changed = tree.set_style(tree.root(), root)?;
        Ok(tree.set_style(self.slots.rail.id()?, rail)? || changed)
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

fn file_row(entry: &Attachment, dragged_file: Rc<Cell<Option<PathBuf>>>) -> View {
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
    .child(file_label(name.into_owned(), TypeRole::TitleSm, INK, 1))
    .child(file_label(
        format!("{source} · {path}"),
        TypeRole::BodySm,
        MUTED,
        2,
    ))
}

fn file_label(value: String, typography: TypeRole, role: &str, lines: u32) -> View {
    label(value, typography, role).style_patch(StylePatch {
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

fn excerpt() -> View {
    oxiview::text("", typeface(TypeRole::BodySm))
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

fn button(actions: &Actions, button: &Button, action: Action) -> View {
    let actions = actions.clone();
    let activate = move || actions.borrow_mut().push_back(action);
    let font = typeface(TypeRole::LabelLg);
    match action {
        Action::AttachFiles => button.primary_view(action.label(), font, activate),
        _ => button.view(action.label(), font, activate),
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
