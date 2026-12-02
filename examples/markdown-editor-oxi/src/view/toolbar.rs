//! File commands share the title row with a separate group of editing tools.

use super::keycaps::keycap;
use super::{Ui, bar, button, command_button, label, px, status_dot, typography};
use crate::commands::Command;
use oxiview_core::{RichText, TextSpan, TextSpanStyle, View, node, rich_text};
use oxiview_style::{
    Alignment, ContentAlignment, LayoutPatch, Overflow, StylePatch,
    linear::{LinearPalette, TypeRole},
};

pub(super) fn toolbar(ui: &Ui) -> View {
    let files = group(5.)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                min_width: Some(px(0.)),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(ui.slots.title.mount(
            label("Untitled.md", TypeRole::TitleSm, "primary-text").style_patch(StylePatch {
                layout: LayoutPatch {
                    min_width: Some(px(0.)),
                    height: Some(px(TypeRole::TitleSm.metrics().line_height)),
                    ..Default::default()
                },
                overflow: Some(Overflow::Clip),
                ..Default::default()
            }),
        ))
        .child(
            ui.slots.dirty_dot.mount(
                status_dot("edited-dot")
                    .semantics(oxiview_core::NodeSemantics::new(
                        oxiview_core::SemanticRole::Status,
                        "Unsaved changes",
                    ))
                    .on_setup(|tree, id| tree.set_visible(id, false)),
            ),
        )
        .child(button(ui, Command::New))
        .child(button(ui, Command::Open))
        .child(
            ui.slots.save.mount(command_button(
                ui,
                Command::Save,
                "button",
                ui.slots
                    .save_label
                    .mount(label("Save", TypeRole::LabelSm, "primary-text")),
            )),
        )
        .child(button(ui, Command::SaveAs));
    let format = group(0.)
        .theme_type("format-group")
        .child(format_button(ui, Command::Bold))
        .child(format_button(ui, Command::Italic));
    let find = button(ui, Command::Find).child(keycap("⌘F"));
    bar("editor-toolbar", 42.)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                justify_content: Some(ContentAlignment::SpaceBetween),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(files)
        .child(group(5.).child(format).child(find))
}

fn group(gap: f64) -> View {
    node().style_patch(StylePatch {
        layout: LayoutPatch {
            align_items: Some(Alignment::Center),
            column_gap: Some(px(gap)),
            ..Default::default()
        },
        ..Default::default()
    })
}

fn format_button(ui: &Ui, cmd: Command) -> View {
    let (letter, style) = match cmd {
        Command::Bold => (
            "B",
            TextSpanStyle {
                weight: Some(700),
                ..Default::default()
            },
        ),
        _ => (
            "I",
            TextSpanStyle {
                italic: true,
                family: Some("Georgia, serif, Noto Sans".into()),
                ..Default::default()
            },
        ),
    };
    let value = RichText::new(
        letter,
        vec![TextSpan {
            range: 0..letter.len(),
            style,
        }],
    )
    .unwrap_or_else(|_| RichText::plain(letter));
    let caption = rich_text(
        value,
        typography(TypeRole::LabelLg, LinearPalette::light().text_primary),
    )
    .theme_type("primary-text")
    .style_patch(StylePatch {
        hit_test: Some(false),
        ..Default::default()
    });
    command_button(ui, cmd, "format-button", caption)
}
