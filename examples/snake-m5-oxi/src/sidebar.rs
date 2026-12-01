//! Props and reactive bindings for the retained game sidebar.

use crate::controls::ButtonProps;
use oxiview_core::{View, keyed_for, show};
use oxiview_reactive::Memo;
use snake::{
    application::Action,
    game::{Difficulty, Direction},
    presentation::blank,
};
use std::{rc::Rc, sync::atomic::Ordering};

oxiview_macros::oxi_module!("src/sidebar.oxi");

struct ScoreProps {
    ui: Ui,
    caption: &'static str,
    value: Memo<u32>,
    accent: bool,
}

fn score_props(ui: &Ui) -> [ScoreProps; 2] {
    let score = ScoreProps {
        ui: ui.clone(),
        caption: "SCORE",
        value: ui.score,
        accent: true,
    };
    let best = ScoreProps {
        ui: ui.clone(),
        caption: "SESSION BEST",
        value: ui.best,
        accent: false,
    };
    [score, best]
}

fn game_actions(ui: &Ui) -> [ButtonProps; 2] {
    let primary = ButtonProps {
        ui: ui.clone(),
        action: Action::Primary,
        caption: "Start game",
        primary: true,
        compact: false,
        overlay: false,
    };
    let restart = ButtonProps {
        ui: ui.clone(),
        action: Action::NewGame,
        caption: "New game",
        primary: false,
        compact: false,
        overlay: false,
    };
    [primary, restart]
}

fn pace_buttons(ui: &Ui) -> Vec<View> {
    [Difficulty::Chill, Difficulty::Classic, Difficulty::Swift]
        .into_iter()
        .map(|difficulty| {
            let props = ButtonProps {
                ui: ui.clone(),
                action: Action::Difficulty(difficulty),
                caption: difficulty.name(),
                primary: false,
                compact: true,
                overlay: false,
            };
            action_button(props)
        })
        .collect()
}

fn direction_buttons(ui: &Ui) -> [View; 4] {
    let make_direction = |direction, caption| {
        let props = ButtonProps {
            ui: ui.clone(),
            action: Action::Turn(direction),
            caption,
            primary: false,
            compact: true,
            overlay: false,
        };
        action_button(props)
    };
    [
        make_direction(Direction::Up, "↑"),
        make_direction(Direction::Left, "←"),
        make_direction(Direction::Down, "↓"),
        make_direction(Direction::Right, "→"),
    ]
}

fn recent_runs(ui: &Ui) -> (View, View) {
    let empty_ui = ui.clone();
    let empty_history = show(ui.history_empty, move || {
        Ok(label(
            &empty_ui,
            "Your completed runs\nwill appear here.",
            TypeRole::BodySm,
            "muted",
        ))
    })
    .style(blank(column()));
    let history_ui = ui.clone();
    let history_slot = Rc::clone(&ui.slots.history);
    let history = keyed_for(
        ui.history,
        |run| run.id,
        move |run| Ok(history_row(history_ui.clone(), run)),
    )
    .style(blank(LayoutStyle {
        row_gap: px(5.0),
        ..column()
    }))
    .on_mount(move |id| history_slot.set(Some(id)));
    (empty_history, history)
}

fn history_labels(ui: &Ui, run: Signal<RunSummary>) -> (View, View) {
    ui.counters.history_mounts.fetch_add(1, Ordering::SeqCst);
    let title = label(ui, "Run", TypeRole::BodyMd, "muted")
        .bind_text(move || {
            let item = run.get()?;
            Ok(format!(
                "Run {:02}  ·  {}",
                item.id,
                if item.won {
                    "Cleared".into()
                } else {
                    format!("Level {}", item.level)
                }
            ))
        })
        .style(blank(LayoutStyle {
            flex_grow: 1.0,
            min_width: px(0.0),
            ..Default::default()
        }));
    let score = label(ui, "0", TypeRole::CodeSm, "text")
        .bind_text(move || Ok(run.get()?.score.to_string()));
    (title, score)
}
