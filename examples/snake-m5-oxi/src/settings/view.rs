//! Retained settings step controls, shortcut recorder and footer.

use super::{Command, Settings};
use crate::{
    Ui,
    controls::button_patch,
    shortcuts::{CLOSE, OPEN, ShortcutPart, ShortcutParts, named},
};
use oxiview_core::{
    Action, FocusPolicy, KeyBinding, Keymap, NodeId, NodeSemantics, SemanticRole, UiError, View,
    component, keyed_for, node, show,
};
use oxiview_platform::KeyCode;
use oxiview_reactive::Signal;
use oxiview_style::{
    Alignment, ContentAlignment, Display, Edges, LayoutStyle, Length, Style, StylePatch,
    linear::{LinearMetrics as M, TypeRole},
};
use snake::{
    chrome::{centered_label, keycap, label, shortcut_bar, themed_layout},
    presentation::{blank, column, px, row},
};
use std::{cell::Cell, rc::Rc};

pub(crate) fn shortcut_hints(ui: &Ui) -> View {
    let keys = [ui.settings.pause_key, ui.settings.new_game_key].map(|key| key_row(ui, key));
    shortcut_bar(ui, keys)
}

pub(crate) fn notice(ui: &Ui) -> View {
    let settings = ui.settings.clone();
    let phase = ui.phase;
    snake::chrome::game_notice_with(ui, move || {
        if let Some(error) = settings.theme_error.get()? {
            return Ok(Some(error));
        }
        if !settings.open.get()? {
            return Ok(None);
        }
        let state = snake::presentation::phase_caption(phase.get()?);
        let message = settings.status.get()?;
        Ok(Some(match message.as_str() {
            "" => state.into(),
            "Saved." => format!("{state} · Settings saved"),
            _ => format!("{state} · {message}"),
        }))
    })
}

fn key_row(ui: &Ui, parts: Signal<ShortcutParts>) -> View {
    let game = ui.game.clone();
    keyed_for(parts, Clone::clone, move |part| {
        let (_, part) = part
            .get()
            .map_err(|error| UiError::Reactive(error.to_string()))?;
        Ok(match part {
            ShortcutPart::Key(key) => keycap(&key),
            ShortcutPart::Separator(separator) => {
                label(&game, separator.trim(), TypeRole::CaptionXs, "muted")
            }
        })
    })
    .style(blank(LayoutStyle {
        column_gap: px(4.),
        ..row()
    }))
}

fn button(
    ui: &Ui,
    id: &'static str,
    description: &'static str,
    command: Command,
    face: View,
    slot: fn(&super::Controls) -> &Cell<Option<NodeId>>,
) -> View {
    let sender = ui.settings.send.clone();
    let controls = Rc::clone(&ui.settings.controls);
    node()
        .theme_type("button")
        .style_patch(button_patch(0., 30.))
        .semantics(NodeSemantics::new(SemanticRole::Button, description))
        .focusable(FocusPolicy::Tab)
        .on_action(Action::new(id, description), move |_, _, _| {
            let _ = sender.send(command);
        })
        .activate_with(id)
        .on_mount(move |node| slot(&controls).set(Some(node)))
        .child(face)
}

fn label_button(ui: &Ui, title: &str) -> View {
    centered_label(ui, title, TypeRole::LabelLg, "button_label")
}

fn cycle_label(ui: &Ui, selection: Signal<String>) -> View {
    node()
        .style(blank(LayoutStyle {
            padding: Edges {
                left: px(8.),
                right: px(8.),
                ..Edges::all(px(0.))
            },
            width: Length::Percent(1.),
            justify_content: ContentAlignment::SpaceBetween,
            ..row()
        }))
        .children([
            label(ui, "‹", TypeRole::LabelLg, "caption"),
            label(ui, "", TypeRole::LabelLg, "button_label").bind_text(move || selection.get()),
            label(ui, "›", TypeRole::LabelLg, "caption"),
        ])
}

pub(crate) fn opener(ui: &Ui) -> View {
    button(
        ui,
        OPEN,
        "Open settings",
        Command::Open,
        label_button(ui, "Settings"),
        |s| &s.opener,
    )
    .style_patch(button_patch(76., 28.))
}

fn directional(
    view: View,
    settings: &Settings,
    left: &'static str,
    right: &'static str,
    command: fn(bool) -> Command,
) -> Result<View, UiError> {
    let sender = settings.send.clone();
    let other = sender.clone();
    let keymap = Keymap::new([
        KeyBinding::new(left, [named(KeyCode::ArrowLeft)]),
        KeyBinding::new(right, [named(KeyCode::ArrowRight)]),
    ])
    .map_err(|e| UiError::View(e.to_string()))?;
    Ok(view
        .keymap(keymap)
        .on_action(Action::new(left, "Previous option"), move |_, _, _| {
            let _ = sender.send(command(false));
        })
        .on_action(Action::new(right, "Next option"), move |_, _, _| {
            let _ = other.send(command(true));
        }))
}

fn field(ui: &Ui, caption: &str, control: View) -> View {
    node()
        .style(blank(LayoutStyle {
            row_gap: px(3.),
            ..column()
        }))
        .child(label(ui, caption, TypeRole::CaptionXs, "muted"))
        .child(control)
}

pub(crate) fn panel(ui: Ui) -> View {
    component(move || panel_content(ui))
}

fn panel_content(ui: Ui) -> Result<View, UiError> {
    let settings = &ui.settings;
    let fields = settings_fields(&ui)?;
    let close = button(
        &ui,
        CLOSE,
        "Close settings",
        Command::Close,
        label_button(&ui, "Done"),
        |s| &s.close,
    )
    .style_patch(button_patch(60., 30.));
    let panel = if settings.builder_panel {
        node()
            .theme_type("settings")
            .style_patch(panel_patch())
            .child(
                node()
                    .style(fields_style())
                    .children(fields)
                    .child(node().style(spacer()))
                    .child(close),
            )
    } else {
        oxiview_macros::oxi_view!("src/settings/panel.oxi")
    };
    let controls = Rc::clone(&settings.controls);
    let sender = settings.send.clone();
    let retry = sender.clone();
    let keymap = Keymap::new([
        KeyBinding::new(CLOSE, [named(KeyCode::Escape)]),
        KeyBinding::new("snake.settings.retry", [named(KeyCode::F5)]),
    ])
    .map_err(|e| UiError::View(e.to_string()))?;
    Ok(panel
        .on_mount(move |id| controls.panel.set(Some(id)))
        .keymap(keymap)
        .on_action(Action::new(CLOSE, "Close settings"), move |_, _, _| {
            let _ = sender.send(Command::Close);
        })
        .on_action(
            Action::new("snake.settings.retry", "Retry saving"),
            move |_, _, _| {
                let _ = retry.send(Command::Retry);
            },
        ))
}

fn panel_patch() -> StylePatch {
    themed_layout(LayoutStyle {
        margin: Edges {
            left: px(14.),
            right: px(14.),
            ..Edges::all(px(0.))
        },
        padding: Edges::all(px(M::SPACE_3)),
        row_gap: px(M::SPACE_2),
        border_width: Edges::all(M::BORDER_WIDTH),
        ..column()
    })
}

fn fields_style() -> Style {
    blank(LayoutStyle {
        align_items: Alignment::End,
        column_gap: px(M::SPACE_3),
        ..row()
    })
}

fn spacer() -> Style {
    blank(LayoutStyle {
        flex_grow: 1.0,
        ..Default::default()
    })
}

fn settings_fields(ui: &Ui) -> Result<[View; 3], UiError> {
    Ok([appearance_field(ui)?, action_field(ui)?, recorder(ui)])
}

fn appearance_field(ui: &Ui) -> Result<View, UiError> {
    let settings = &ui.settings;
    let palette = settings.palette_label;
    let appearance = button(
        ui,
        "snake.appearance.cycle",
        "Next appearance",
        Command::Appearance(true),
        cycle_label(ui, palette),
        |s| &s.appearance,
    )
    .style_patch(button_patch(98., 30.))
    .bind_semantics(move || {
        Ok(Some(
            NodeSemantics::new(SemanticRole::Button, "Appearance").with_value(palette.get()?),
        ))
    });
    Ok(field(
        ui,
        "Appearance",
        directional(
            appearance,
            settings,
            "snake.appearance.previous",
            "snake.appearance.next",
            Command::Appearance,
        )?,
    ))
}

fn action_field(ui: &Ui) -> Result<View, UiError> {
    let settings = &ui.settings;
    let action_label = settings.action_label;
    let selection = button(
        ui,
        "snake.binding.cycle",
        "Select Action",
        Command::SelectAction(true),
        cycle_label(ui, action_label),
        |s| &s.selection,
    )
    .style_patch(button_patch(102., 30.))
    .bind_semantics(move || {
        Ok(Some(
            NodeSemantics::new(SemanticRole::Button, "Game action").with_value(action_label.get()?),
        ))
    });
    Ok(field(
        ui,
        "Game action",
        directional(
            selection,
            settings,
            "snake.binding.previous",
            "snake.binding.next",
            Command::SelectAction,
        )?,
    ))
}

fn recorder(ui: &Ui) -> View {
    let settings = &ui.settings;
    let current = settings.shortcut_label;
    let recording = settings.recording;
    let recording_ui = ui.clone();
    let prompt = show(recording, move || {
        Ok(label(
            &recording_ui,
            "Press a key…",
            TypeRole::BodySm,
            "muted",
        ))
    });
    let keys = key_row(ui, current).bind_style(move || {
        Ok(blank(LayoutStyle {
            display: if recording.get()? {
                Display::None
            } else {
                Display::Flex
            },
            column_gap: px(4.),
            ..row()
        }))
    });
    let record = button(
        ui,
        "snake.binding.record",
        "Record shortcut",
        Command::Record,
        node().style(blank(row())).children([keys, prompt]),
        |s| &s.record,
    )
    .style_patch(StylePatch {
        layout: oxiview_style::LayoutPatch {
            min_width: Some(px(92.)),
            padding: Some(Edges {
                left: px(8.),
                right: px(8.),
                ..Edges::all(px(0.))
            }),
            ..Default::default()
        },
        ..Default::default()
    })
    .bind_semantics(move || {
        let value: String = if recording.get()? {
            "Press a key…".into()
        } else {
            current
                .get()?
                .iter()
                .map(|(_, part)| part.caption())
                .collect()
        };
        Ok(Some(
            NodeSemantics::new(SemanticRole::Button, "Record shortcut").with_value(value),
        ))
    });
    field(ui, "Shortcut", record)
}
