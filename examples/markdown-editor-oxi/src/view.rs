//! Persistent application shell, document panes and inline command bars.

#[path = "../../../crates/oxiview-widgets/src/controls/glyph/keycap.rs"]
mod keycaps;
mod pane;
mod toolbar;

use pane::{preview_pane, source_pane};
use toolbar::toolbar;

use crate::commands::{Command, Commands, EMPTY_QUERY_NOTICE};
use oxiview_base::{Color, CornerRadii};
use oxiview_core::{
    Action, Editable, FocusPolicy, NodeId, NodeSemantics, SemanticRole, TextStyle, UiError, View,
    editable_text, linear_text_style, node, text,
};
use oxiview_style::{
    Alignment, ContentAlignment, Edges, FlexDirection, LayoutPatch, LayoutStyle, Length, Overflow,
    Style, StylePatch,
    linear::{LinearMetrics as Metrics, LinearPalette, TypeRole},
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Default)]
pub(crate) struct Slot(Rc<Cell<Option<NodeId>>>);
impl Slot {
    fn mount(&self, view: View) -> View {
        let slot = self.0.clone();
        view.on_mount(move |id| slot.set(Some(id)))
    }
    pub(crate) fn get(&self) -> Result<NodeId, UiError> {
        self.0
            .get()
            .ok_or_else(|| UiError::View("Expected a mounted editor view".into()))
    }
}

#[derive(Clone, Default)]
pub(crate) struct Slots {
    pub(crate) title: Slot,
    pub(crate) dirty_dot: Slot,
    pub(crate) save: Slot,
    pub(crate) save_label: Slot,
    pub(crate) status: Slot,
    pub(crate) position: Slot,
    pub(crate) preview: Slot,
    pub(crate) find: Slot,
    pub(crate) find_error: Slot,
    pub(crate) guard: Slot,
}

#[derive(Clone)]
pub(crate) struct Ui {
    pub(crate) source: Editable,
    pub(crate) query: Editable,
    pub(crate) replacement: Editable,
    pub(crate) slots: Slots,
    pub(crate) commands: Commands,
}

/// Keeps headless shaping deterministic while preserving the production type metrics.
pub(crate) fn typography(role: TypeRole, color: Color) -> TextStyle {
    let style = linear_text_style(role, color);
    #[cfg(test)]
    let style = TextStyle {
        family: Some(
            if matches!(role, TypeRole::CodeMd | TypeRole::CodeSm) {
                "Oxiview Code Fixture, Noto Sans, Noto Sans Arabic, Oxiview Editing Fixture"
            } else {
                "Noto Sans, Noto Sans Arabic, Oxiview Editing Fixture"
            }
            .into(),
        ),
        ..style
    };
    style
}

fn px(n: f64) -> Length {
    Length::Points(n)
}

fn padding(x: f64, y: f64) -> Edges<Length> {
    Edges {
        left: px(x),
        right: px(x),
        top: px(y),
        bottom: px(y),
    }
}

fn fill() -> LayoutPatch {
    LayoutPatch {
        flex_grow: Some(1.),
        flex_basis: Some(px(0.)),
        min_width: Some(px(0.)),
        min_height: Some(px(0.)),
        ..LayoutPatch::default()
    }
}

fn label(value: &str, role: TypeRole, theme: &str) -> View {
    text(value, typography(role, LinearPalette::light().text_primary))
        .theme_type(theme)
        .style_patch(StylePatch {
            hit_test: Some(false),
            ..StylePatch::default()
        })
}

fn status_dot(theme: &str) -> View {
    node().theme_type(theme).style_patch(StylePatch {
        layout: LayoutPatch {
            width: Some(px(6.)),
            height: Some(px(6.)),
            flex_shrink: Some(0.),
            ..Default::default()
        },
        border_radii: Some(CornerRadii::uniform(3.)),
        hit_test: Some(false),
        ..Default::default()
    })
}

fn button(ui: &Ui, cmd: Command) -> View {
    let (face, foreground) = match cmd {
        Command::Save => ("primary-button", "on-accent"),
        Command::Discard => ("danger-button", "primary-text"),
        _ => ("button", "primary-text"),
    };
    // A command caption stays on one line at fractional scales and under font fallback.
    let caption = cmd.label().replace(' ', "\u{a0}");
    command_button(
        ui,
        cmd,
        face,
        label(&caption, TypeRole::LabelSm, foreground),
    )
}

fn command_button(ui: &Ui, cmd: Command, face: &str, caption: View) -> View {
    let commands = ui.commands.clone();
    let layout = match cmd {
        Command::Bold | Command::Italic => LayoutPatch {
            width: Some(px(26.)),
            height: Some(px(24.)),
            ..LayoutPatch::default()
        },
        _ => LayoutPatch {
            height: Some(px(28.)),
            padding: Some(padding(9., 0.)),
            border_width: Some(Edges::all(Metrics::BORDER_WIDTH)),
            column_gap: Some(px(5.)),
            ..LayoutPatch::default()
        },
    };
    node()
        .theme_type(face)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                flex_shrink: Some(0.),
                align_items: Some(Alignment::Center),
                justify_content: Some(ContentAlignment::Center),
                ..layout
            },
            ..StylePatch::default()
        })
        .focusable(FocusPolicy::Tab)
        .semantics(NodeSemantics::new(SemanticRole::Button, cmd.label()))
        .on_action(Action::new(cmd.id(), cmd.label()), move |_, _, _| {
            commands.push(cmd);
        })
        .activate_with(cmd.id())
        .child(caption)
}

pub(crate) fn root_style() -> Style {
    Style {
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            ..Default::default()
        },
        ..Default::default()
    }
}

pub(super) fn shell_patch() -> StylePatch {
    StylePatch {
        layout: LayoutPatch {
            flex_direction: Some(FlexDirection::Column),
            ..fill()
        },
        ..StylePatch::default()
    }
}

pub(super) fn workspace_patch() -> StylePatch {
    StylePatch {
        layout: LayoutPatch {
            column_gap: Some(px(10.)),
            padding: Some(padding(12., 10.)),
            ..fill()
        },
        ..StylePatch::default()
    }
}

fn bar(theme: &str, height: f64) -> View {
    node().theme_type(theme).style_patch(StylePatch {
        layout: LayoutPatch {
            height: Some(px(height)),
            flex_shrink: Some(0.),
            padding: Some(padding(Metrics::SPACE_3, 0.)),
            column_gap: Some(px(Metrics::SPACE_2)),
            align_items: Some(Alignment::Center),
            ..LayoutPatch::default()
        },
        ..StylePatch::default()
    })
}

fn editor(control: Editable, name: &str, role: TypeRole) -> View {
    editable_text(
        control,
        typography(role, LinearPalette::light().text_primary),
    )
    .semantics(NodeSemantics::new(SemanticRole::TextBox, name))
    .style_patch(StylePatch {
        overflow: Some(Overflow::Clip),
        ..StylePatch::default()
    })
}

pub(crate) const FIND_FIELD: &str = "text-field";
pub(crate) const INVALID_FIND_FIELD: &str = "text-field-error";

fn search_field(control: Editable, name: &str) -> View {
    editor(control, name, TypeRole::BodyMd)
        .theme_type(FIND_FIELD)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                height: Some(px(Metrics::COMFORTABLE_CONTROL_MAX)),
                min_width: Some(px(72.)),
                max_width: Some(px(200.)),
                padding: Some(padding(Metrics::SPACE_3, Metrics::SPACE_2 - 1.)),
                border_width: Some(Edges::all(Metrics::BORDER_WIDTH)),
                flex_basis: Some(px(0.)),
                flex_grow: Some(1.),
                ..LayoutPatch::default()
            },
            ..StylePatch::default()
        })
}

pub(super) fn find_bar(ui: &Ui) -> View {
    ui.slots.find.mount(
        bar("chrome", 48.)
            .child(label("Find", TypeRole::LabelSm, "secondary-text"))
            .child(search_field(ui.query.clone(), "Find in Markdown source"))
            .child(
                ui.slots.find_error.mount(
                    label(EMPTY_QUERY_NOTICE, TypeRole::BodySm, "error-label")
                        .semantics(NodeSemantics::new(SemanticRole::Alert, EMPTY_QUERY_NOTICE)),
                ),
            )
            .child(label("Replace with", TypeRole::LabelSm, "secondary-text"))
            .child(search_field(ui.replacement.clone(), "Replacement text"))
            .children(
                [
                    Command::Previous,
                    Command::Next,
                    Command::Replace,
                    Command::ReplaceAll,
                    Command::Dismiss,
                ]
                .into_iter()
                .map(|cmd| button(ui, cmd)),
            ),
    )
}

pub(super) fn prompt(ui: &Ui) -> View {
    ui.slots.guard.mount(
        bar("warning-bar", 48.)
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    border_width: Some(Edges::all(Metrics::BORDER_WIDTH)),
                    ..LayoutPatch::default()
                },
                ..StylePatch::default()
            })
            .child(label(
                "Save changes to this document?",
                TypeRole::TitleSm,
                "warning-label",
            ))
            .children(
                [Command::Save, Command::Discard, Command::KeepWriting]
                    .into_iter()
                    .map(|cmd| button(ui, cmd)),
            ),
    )
}

pub(super) fn footer(ui: &Ui) -> View {
    let message = ui.slots.status.mount(
        label("Ready", TypeRole::BodySm, "secondary-text")
            .semantics(NodeSemantics::new(SemanticRole::Status, "Ready"))
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    min_width: Some(px(0.)),
                    ..LayoutPatch::default()
                },
                overflow: Some(Overflow::Clip),
                ..StylePatch::default()
            }),
    );
    let position = ui.slots.position.mount(
        label("", TypeRole::TabularSm, "secondary-text").style_patch(StylePatch {
            layout: LayoutPatch {
                flex_shrink: Some(0.),
                ..LayoutPatch::default()
            },
            ..StylePatch::default()
        }),
    );
    bar("editor-footer", 28.)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                justify_content: Some(ContentAlignment::SpaceBetween),
                ..LayoutPatch::default()
            },
            ..StylePatch::default()
        })
        .child(message)
        .child(position)
}

oxiview_macros::oxi_module!("src/screen.oxi");
