//! A single retained pace track shared by all Snake screen authoring styles.

use super::{label, themed_layout};
use crate::{
    application::Action,
    game::Difficulty,
    presentation::{Ui, px, row},
};
use oxiview_base::Affine;
use oxiview_core::{
    Action as UiAction, FocusPolicy, NodeSemantics, SemanticRole, UiError, View, node,
};
use oxiview_reactive::{Memo, ReactiveError, effect};
use oxiview_style::{
    ContentAlignment, Edges, LayoutStyle, StylePatch,
    linear::{LinearMetrics, TypeRole},
};

/// Returns the keyboard Action identifier for a pace option.
pub const fn pace_action_id(pace: Difficulty) -> &'static str {
    match pace {
        Difficulty::Chill => "snake.pace.chill",
        Difficulty::Classic => "snake.pace.classic",
        Difficulty::Swift => "snake.pace.swift",
    }
}

/// Mounts three equal options on one inset track. The keyboard-aware screen opts into Tab focus.
pub fn pace_track(ui: &Ui, focus: FocusPolicy) -> View {
    let phase = ui.phase;
    node()
        .theme_type("pace-track")
        .style_patch(themed_layout(LayoutStyle {
            height: px(32.),
            padding: Edges::all(px(2.)),
            border_width: Edges::all(1.),
            ..row()
        }))
        .semantics(NodeSemantics::new(SemanticRole::RadioGroup, "Pace"))
        .bind_disabled(move || Ok(!phase.get()?.allows_pace_change()))
        .children(
            [Difficulty::Chill, Difficulty::Classic, Difficulty::Swift]
                .map(|pace| option(ui, pace, focus)),
        )
}

fn option(ui: &Ui, pace: Difficulty, focus: FocusPolicy) -> View {
    let difficulty = ui.difficulty;
    let phase = ui.phase;
    let action = Action::Difficulty(pace);
    let slot = ui.slots.button(action);
    let game = ui.clone();
    let label = label(ui, pace.name(), TypeRole::LabelLg, "pace-label");
    let face = node().style_patch(StylePatch {
        layout: LayoutStyle {
            height: px(26.),
            flex_basis: px(0.),
            flex_grow: 1.,
            justify_content: ContentAlignment::Center,
            ..row()
        }
        .into(),
        ..Default::default()
    });
    bind_role(face, difficulty, pace, ["pace-option", "pace-selected"])
        .child(bind_role(
            label,
            difficulty,
            pace,
            ["pace-label", "pace-label-selected"],
        ))
        .on_binding(move |id, sender| {
            effect(move || {
                // Retain the selected thumb and settle availability in the same simulation frame.
                let dim = !phase.get()?.allows_pace_change() && difficulty.get()? != pace;
                let opacity = if dim {
                    LinearMetrics::DISABLED_OPACITY
                } else {
                    1.
                };
                sender
                    .set_composite(id, Affine::IDENTITY, opacity)
                    .map_err(|error| ReactiveError::User(error.to_string()))
            })
            .map(|_| ())
            .map_err(|error| UiError::Reactive(error.to_string()))
        })
        .focusable(focus)
        .bind_semantics(move || {
            Ok(Some(
                NodeSemantics::new(SemanticRole::Radio, pace.name())
                    .with_checked((difficulty.get()? == pace).into()),
            ))
        })
        .on_mount(move |id| slot.set(Some(id)))
        .on_action(
            UiAction::new(pace_action_id(pace), pace.name()),
            move |_, _, _| {
                game.request_action(action);
            },
        )
        .activate_with(pace_action_id(pace))
}

fn bind_role(
    view: View,
    difficulty: Memo<Difficulty>,
    pace: Difficulty,
    [idle, selected]: [&'static str; 2],
) -> View {
    view.theme_type(idle).on_binding(move |id, sender| {
        effect(move || {
            let role = if difficulty.get()? == pace {
                selected
            } else {
                idle
            };
            sender
                .set_theme_type(id, role)
                .map_err(|error| ReactiveError::User(error.to_string()))
        })
        .map(|_| ())
        .map_err(|error| UiError::Reactive(error.to_string()))
    })
}
