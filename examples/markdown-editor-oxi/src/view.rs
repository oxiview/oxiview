//! Persistent application shell, document panes and inline command bars.

use crate::commands::{Command, Commands, EMPTY_QUERY_NOTICE};
use oxiview_base::Color;
use oxiview_core::{
    Action, Editable, FocusPolicy, NodeId, NodeSemantics, TextStyle, TextSystem, View,
    editable_text, linear_text_style, node, text,
};
use oxiview_style::{
    Alignment, ContentAlignment, Edges, FlexDirection, LayoutPatch, LayoutStyle, Length, Overflow,
    Style, StylePatch,
    linear::{LinearMetrics as Metrics, LinearPalette, TypeRole},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone, Default)]
pub(crate) struct Slot(Rc<Cell<Option<NodeId>>>);
impl Slot {
    fn mount(&self, view: View) -> View {
        let slot = self.0.clone();
        view.on_mount(move |id| slot.set(Some(id)))
    }
    pub(crate) fn get(&self) -> Result<NodeId, oxiview_window::Error> {
        self.0.get().ok_or_else(|| {
            oxiview_window::Error::Application("Expected a mounted editor view".into())
        })
    }
}

#[derive(Clone, Default)]
pub(crate) struct Slots {
    pub(crate) title: Slot,
    pub(crate) status: Slot,
    pub(crate) position: Slot,
    pub(crate) preview: Slot,
    pub(crate) find: Slot,
    pub(crate) find_error: Slot,
    pub(crate) guard: Slot,
}

#[derive(Clone)]
pub(crate) struct Ui {
    pub(crate) text: Rc<RefCell<TextSystem>>,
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
            if role.metrics().tabular_nums {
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

fn label(ui: &Ui, value: &str, role: TypeRole, theme: &str) -> View {
    text(
        ui.text.clone(),
        value,
        typography(role, LinearPalette::light().text_primary),
    )
    .theme_type(theme)
    .style_patch(StylePatch {
        hit_test: Some(false),
        ..StylePatch::default()
    })
}

fn button(ui: &Ui, cmd: Command) -> View {
    let commands = ui.commands.clone();
    let (face, foreground) = match cmd {
        Command::Save => ("primary-button", "on-accent"),
        Command::Discard => ("danger-button", "primary-text"),
        _ => ("button", "primary-text"),
    };
    node()
        .theme_type(face)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                height: Some(px(Metrics::COMFORTABLE_CONTROL_MIN)),
                padding: Some(padding(Metrics::SPACE_3, 0.)),
                border_width: Some(Metrics::BORDER_WIDTH),
                flex_shrink: Some(0.),
                align_items: Some(Alignment::Center),
                justify_content: Some(ContentAlignment::Center),
                ..LayoutPatch::default()
            },
            ..StylePatch::default()
        })
        .focusable(FocusPolicy::Tab)
        .semantics(NodeSemantics {
            label: cmd.label().into(),
            role: "button".into(),
            ..Default::default()
        })
        .on_action(Action::new(cmd.id(), cmd.label()), move |_, _, _| {
            commands.push(cmd)
        })
        .activate_with(cmd.id())
        .child(label(ui, cmd.label(), TypeRole::LabelLg, foreground))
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
            column_gap: Some(px(Metrics::SPACE_2)),
            padding: Some(padding(Metrics::SPACE_3, Metrics::SPACE_2)),
            ..fill()
        },
        ..StylePatch::default()
    }
}

pub(super) fn toolbar(ui: &Ui) -> View {
    let title = ui.slots.title.mount(
        label(ui, "Untitled.md", TypeRole::TitleSm, "primary-text").style_patch(StylePatch {
            layout: LayoutPatch {
                min_width: Some(px(0.)),
                height: Some(px(TypeRole::TitleSm.metrics().line_height)),
                ..LayoutPatch::default()
            },
            ..StylePatch::default()
        }),
    );
    let name = node()
        .style_patch(StylePatch {
            layout: LayoutPatch {
                min_width: Some(px(0.)),
                flex_grow: Some(1.),
                align_items: Some(Alignment::Center),
                ..LayoutPatch::default()
            },
            overflow: Some(Overflow::Clip),
            ..StylePatch::default()
        })
        .child(title);
    bar("chrome", 48.)
        .child(name)
        .children(
            [Command::New, Command::Open, Command::Save, Command::SaveAs]
                .into_iter()
                .map(|cmd| button(ui, cmd)),
        )
        .child(toolbar_divider())
        .children(
            [Command::Bold, Command::Italic]
                .into_iter()
                .map(|cmd| button(ui, cmd)),
        )
        .child(toolbar_divider())
        .child(button(ui, Command::Find))
}

fn toolbar_divider() -> View {
    node().theme_type("divider").style_patch(StylePatch {
        hit_test: Some(false),
        layout: LayoutPatch {
            width: Some(px(Metrics::BORDER_WIDTH)),
            height: Some(px(Metrics::SPACE_4)),
            flex_shrink: Some(0.),
            ..LayoutPatch::default()
        },
        ..StylePatch::default()
    })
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

fn editor(ui: &Ui, control: Editable, name: &str, role: TypeRole) -> View {
    editable_text(
        ui.text.clone(),
        control,
        typography(role, LinearPalette::light().text_primary),
    )
    .semantics(NodeSemantics {
        label: name.into(),
        role: "textbox".into(),
        ..Default::default()
    })
    .style_patch(StylePatch {
        overflow: Some(Overflow::Clip),
        ..StylePatch::default()
    })
}

pub(crate) const FIND_FIELD: &str = "text-field";
pub(crate) const INVALID_FIND_FIELD: &str = "text-field-error";

fn search_field(ui: &Ui, control: Editable, name: &str) -> View {
    editor(ui, control, name, TypeRole::BodyMd)
        .theme_type(FIND_FIELD)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                height: Some(px(Metrics::COMFORTABLE_CONTROL_MAX)),
                min_width: Some(px(72.)),
                max_width: Some(px(200.)),
                padding: Some(padding(Metrics::SPACE_3, Metrics::SPACE_2 - 1.)),
                border_width: Some(Metrics::BORDER_WIDTH),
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
            .child(label(ui, "Find", TypeRole::LabelSm, "secondary-text"))
            .child(search_field(
                ui,
                ui.query.clone(),
                "Find in Markdown source",
            ))
            .child(ui.slots.find_error.mount(
                label(ui, EMPTY_QUERY_NOTICE, TypeRole::BodySm, "error-label").semantics(
                    NodeSemantics {
                        label: EMPTY_QUERY_NOTICE.into(),
                        role: "alert".into(),
                        ..NodeSemantics::default()
                    },
                ),
            ))
            .child(label(
                ui,
                "Replace with",
                TypeRole::LabelSm,
                "secondary-text",
            ))
            .child(search_field(ui, ui.replacement.clone(), "Replacement text"))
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
                    border_width: Some(Metrics::BORDER_WIDTH),
                    ..LayoutPatch::default()
                },
                ..StylePatch::default()
            })
            .child(label(
                ui,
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

pub(super) fn pane(ui: &Ui, is_source: bool) -> View {
    let title = if is_source {
        "Markdown source"
    } else {
        "Live preview"
    };
    let header = bar("chrome", Metrics::COMFORTABLE_CONTROL_MIN).child(label(
        ui,
        title,
        TypeRole::TitleSm,
        "secondary-text",
    ));
    let body = if is_source {
        editor(ui, ui.source.clone(), title, TypeRole::CodeMd)
            .theme_type("source-editor")
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    padding: Some(padding(Metrics::SPACE_4, Metrics::SPACE_3)),
                    ..fill()
                },
                ..StylePatch::default()
            })
    } else {
        ui.slots.preview.mount(
            node()
                .semantics(NodeSemantics {
                    label: title.into(),
                    role: "document".into(),
                    ..Default::default()
                })
                .style_patch(StylePatch {
                    layout: fill(),
                    overflow: Some(Overflow::Clip),
                    ..StylePatch::default()
                }),
        )
    };
    node()
        .theme_type("document-pane")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                flex_direction: Some(FlexDirection::Column),
                border_width: Some(Metrics::BORDER_WIDTH),
                ..fill()
            },
            overflow: Some(Overflow::Clip),
            ..StylePatch::default()
        })
        .child(header)
        .child(body)
}

pub(super) fn footer(ui: &Ui) -> View {
    let message = ui.slots.status.mount(
        label(ui, "Ready", TypeRole::BodySm, "secondary-text")
            .semantics(NodeSemantics {
                role: "status".into(),
                label: "Ready".into(),
                ..NodeSemantics::default()
            })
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
        label(ui, "", TypeRole::CodeSm, "secondary-text").style_patch(StylePatch {
            layout: LayoutPatch {
                flex_shrink: Some(0.),
                ..LayoutPatch::default()
            },
            ..StylePatch::default()
        }),
    );
    bar("chrome", Metrics::COMPACT_ROW_MAX)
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
