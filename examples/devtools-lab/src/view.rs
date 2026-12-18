//! Declarative Linear Precision task-board view for DevTools Lab.

use crate::{
    model::{BoardState, TaskItem, filter_tasks},
    theme::{badge, column, install_lab_theme, padding_all, row, tabular_role, text_role},
};
use oxiview::{
    Button, Progress, SegmentOption, Segmented, Signal, TextField, ToastTone, UiError, View,
    component, effect,
    input::{NodeSemantics, SemanticRole},
    keyed_for, node,
    style::{
        Alignment, ContentAlignment, Edges, LayoutPatch, Length, Overflow, StylePatch,
        linear::TypeRole,
    },
    text,
    text::TextStyle,
};

fn reactive_err(error: oxiview::ReactiveError) -> UiError {
    UiError::View(error.to_string())
}

/// Builds the full DevTools Lab task-board view bound to `state`.
///
/// The root view wires labeled reactive effects for progress bar synchronization,
/// filtered task projection, and live counters so the Inspector's Signals graph
/// shows a clear `signal -> memo -> effect` DAG.
pub(crate) fn build_board_view(state: BoardState) -> View {
    component(move || {
        wire_board_effects(state)?;

        let header = build_header(state)?;
        let progress = build_progress_card(state);
        let composer = build_composer(state)?;
        let list = build_task_list(state);

        Ok(column(0.0)
            .debug_name("devtools-lab-root")
            .theme_type("lab-shell")
            .semantics(NodeSemantics::new(
                SemanticRole::Region,
                "DevTools Lab Task Board",
            ))
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    width: Some(Length::Percent(1.0)),
                    height: Some(Length::Percent(1.0)),
                    ..Default::default()
                },
                overflow: Some(Overflow::Clip),
                ..Default::default()
            })
            .on_setup(move |tree, _| {
                install_lab_theme(tree)?;
                tree.set_appearance_mode(state.appearance_mode())?;
                Ok(())
            })
            .child(header)
            .child(
                column(16.0)
                    .debug_name("board-workspace")
                    .style_patch(StylePatch {
                        layout: LayoutPatch {
                            flex_grow: Some(1.0),
                            padding: Some(Edges::all(Length::Points(20.0))),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .child(progress)
                    .child(composer)
                    .child(list),
            ))
    })
}

fn wire_board_effects(state: BoardState) -> Result<(), UiError> {
    let progress_eff = effect(move || {
        let ratio = state.progress_ratio.get()?;
        state.progress_signal.set_if_changed(ratio)?;
        Ok(())
    })
    .map_err(reactive_err)?;
    progress_eff
        .set_label("sync_progress_bar")
        .map_err(reactive_err)?;

    let filter_eff = effect(move || {
        let tasks = state.tasks.get()?;
        let filter_idx = state.filter_index.get()?;
        let visible = filter_tasks(&tasks, filter_idx);
        state.filtered_tasks.set_if_changed(visible)?;
        Ok(())
    })
    .map_err(reactive_err)?;
    filter_eff
        .set_label("sync_filtered_tasks")
        .map_err(reactive_err)?;

    Ok(())
}

fn build_header(state: BoardState) -> Result<View, UiError> {
    let title_block = column(2.0)
        .child(text("DevTools Lab", text_role(TypeRole::HeadlineMd)).theme_type("lab-text-primary"))
        .child(
            text(
                "Linear Precision task board · Cmd+Alt+I toggles Inspector",
                text_role(TypeRole::CaptionXs),
            )
            .theme_type("lab-text-secondary"),
        );

    let counters = build_live_counters(state);
    let appearance_seg = Segmented::default()
        .bound_view(
            "Appearance",
            ["Light", "Dark"],
            text_role(TypeRole::LabelSm),
            state.appearance_index,
        )?
        .debug_name("appearance-segmented");

    Ok(row(12.0)
        .debug_name("board-header")
        .theme_type("lab-header")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                justify_content: Some(ContentAlignment::SpaceBetween),
                padding: Some(Edges::axes(Length::Points(12.0), Length::Points(20.0))),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(title_block)
        .child(row(12.0).child(counters).child(appearance_seg)))
}

fn build_live_counters(state: BoardState) -> View {
    let summary_text = text("1/4 done · 0 clicks", tabular_role(TypeRole::TabularSm))
        .debug_name("live-counters")
        .theme_type("lab-text-secondary")
        .on_binding(move |id, sender| {
            let eff = effect(move || {
                let total = state.tasks.get()?.len();
                let done = state.completed_count.get()?;
                let clicks = state.interaction_count.get()?;
                let unit = if clicks == 1 { "click" } else { "clicks" };
                let label = format!("{done}/{total} done · {clicks} {unit}");
                sender
                    .update(id, move |tree| tree.set_text(id, label))
                    .map_err(|e| oxiview::ReactiveError::User(e.to_string()))
            })
            .map_err(reactive_err)?;
            eff.set_label("render_counters").map_err(reactive_err)?;
            Ok(())
        });

    node()
        .theme_type("lab-badge")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                display: Some(oxiview::style::Display::Flex),
                align_items: Some(Alignment::Center),
                padding: Some(Edges::axes(Length::Points(4.0), Length::Points(10.0))),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(summary_text)
}

fn build_progress_card(state: BoardState) -> View {
    let pct_label = text("25%", tabular_role(TypeRole::TabularSm))
        .debug_name("progress-percent")
        .theme_type("lab-text-primary")
        .on_binding(move |id, sender| {
            let eff = effect(move || {
                let pct = (state.progress_ratio.get()? * 100.0).round() as u32;
                let label = format!("{pct}%");
                sender
                    .update(id, move |tree| tree.set_text(id, label))
                    .map_err(|e| oxiview::ReactiveError::User(e.to_string()))
            })
            .map_err(reactive_err)?;
            eff.set_label("render_progress_label")
                .map_err(reactive_err)?;
            Ok(())
        });

    let top_row = row(8.0)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                justify_content: Some(ContentAlignment::SpaceBetween),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(
            text("Milestone Completion", text_role(TypeRole::TitleSm))
                .theme_type("lab-text-primary"),
        )
        .child(pct_label);

    let bar = Progress::determinate(state.progress_signal)
        .tone(ToastTone::Info)
        .height(8.0)
        .view()
        .debug_name("progress-bar");

    column(10.0)
        .debug_name("progress-card")
        .theme_type("lab-card")
        .semantics(NodeSemantics::new(SemanticRole::Region, "Progress Card"))
        .style_patch(padding_all(16.0))
        .child(top_row)
        .child(bar)
}

fn build_composer(state: BoardState) -> Result<View, UiError> {
    let field = TextField::new("")
        .with_placeholder("Add a new task title...")
        .bound_view(
            "New task title",
            text_role(TypeRole::BodyMd),
            state.draft_title,
        )
        .debug_name("task-title-field")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                flex_grow: Some(1.0),
                ..Default::default()
            },
            ..Default::default()
        });

    let add_btn = Button::default()
        .primary_view("Add Task", TextStyle::default(), move || {
            let _ = state.add_draft_task();
        })
        .debug_name("add-task-button");

    let filter_seg = Segmented::from_options(
        state.filter_index,
        vec![
            SegmentOption::new(0, "All"),
            SegmentOption::new(1, "Active"),
            SegmentOption::new(2, "Done"),
        ],
    )
    .selection_view("Task Filter", text_role(TypeRole::LabelSm))?
    .debug_name("filter-segmented")
    .style_patch(StylePatch {
        layout: LayoutPatch {
            flex_shrink: Some(0.0),
            min_width: Some(Length::Points(186.0)),
            ..Default::default()
        },
        ..Default::default()
    });

    Ok(row(10.0)
        .debug_name("composer-row")
        .child(field)
        .child(add_btn)
        .child(filter_seg))
}

fn build_task_list(state: BoardState) -> View {
    let keyed = keyed_for(
        state.filtered_tasks,
        |task: &TaskItem| task.id,
        move |item_signal: Signal<TaskItem>| Ok(build_task_row(state, item_signal)),
    )
    .debug_name("task-list-items")
    .style_patch(StylePatch {
        layout: LayoutPatch {
            display: Some(oxiview::style::Display::Flex),
            flex_direction: Some(oxiview::style::FlexDirection::Column),
            row_gap: Some(Length::Points(8.0)),
            ..Default::default()
        },
        ..Default::default()
    });

    column(8.0)
        .debug_name("task-list-section")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                flex_grow: Some(1.0),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(text("Tasks", text_role(TypeRole::LabelSm)).theme_type("lab-text-secondary"))
        .child(keyed)
}

fn build_task_row(state: BoardState, item: Signal<TaskItem>) -> View {
    let initial = oxiview::reactive::untrack(|| item.get()).unwrap_or(TaskItem {
        id: 0,
        title: String::new(),
        done: false,
        tag: "Board",
    });
    let task_id = initial.id;
    let row_name = format!("task-row-{task_id}");
    let semantic_name = format!("Task {task_id}: {}", initial.title);
    let initial_status = if initial.done { "Done" } else { "Open" };

    let title_view = text(initial.title, text_role(TypeRole::BodyMd))
        .theme_type("lab-text-primary")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                flex_grow: Some(1.0),
                ..Default::default()
            },
            ..Default::default()
        });

    let status_view = text(initial_status, tabular_role(TypeRole::CaptionXs))
        .debug_name(format!("task-status-{task_id}"))
        .theme_type("lab-text-secondary")
        .on_binding(move |id, sender| {
            let eff = effect(move || {
                let current = item.get()?;
                let label = if current.done { "Done" } else { "Open" };
                sender
                    .update(id, move |tree| tree.set_text(id, label))
                    .map_err(|e| oxiview::ReactiveError::User(e.to_string()))
            })
            .map_err(reactive_err)?;
            eff.set_label(format!("render_task_status_{task_id}"))
                .map_err(reactive_err)?;
            Ok(())
        });

    let status_pill = node()
        .theme_type("lab-badge")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                display: Some(oxiview::style::Display::Flex),
                align_items: Some(Alignment::Center),
                padding: Some(Edges::axes(Length::Points(2.0), Length::Points(8.0))),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(status_view);

    let toggle_btn = Button::default()
        .view("Toggle", TextStyle::default(), move || {
            let _ = state.toggle_task(task_id);
        })
        .debug_name(format!("toggle-task-{task_id}"));

    row(10.0)
        .debug_name(row_name)
        .theme_type("lab-row")
        .on_binding(move |id, sender| {
            let binding = effect(move || {
                let done = item.with(|task| task.done)?;
                sender
                    .set_theme_type(id, if done { "lab-row-done" } else { "lab-row" })
                    .map_err(|error| oxiview::ReactiveError::User(error.to_string()))
            })
            .map_err(reactive_err)?;
            binding
                .set_label(format!("render_task_row_{task_id}"))
                .map_err(reactive_err)
        })
        .semantics(NodeSemantics::new(SemanticRole::Row, semantic_name))
        .style_patch(StylePatch {
            layout: LayoutPatch {
                padding: Some(Edges::axes(Length::Points(10.0), Length::Points(12.0))),
                justify_content: Some(ContentAlignment::SpaceBetween),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(badge(initial.tag, true))
        .child(title_view)
        .child(status_pill)
        .child(toggle_btn)
}
