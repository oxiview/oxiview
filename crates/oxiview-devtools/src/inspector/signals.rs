//! Signals tab: reactive dependency DAG, selected-node details, and trigger trace list.

use super::{
    InspectorCommand, InspectorSnapshot,
    elements::{reactive_err, reactive_inline, reactive_view},
    theme::{
        badge, card, clip_pane, column, flex_fill, padding_all, row, tabular_text, toolbar, ui_text,
    },
    view::InspectorCallbacks,
};
use oxiview_base::Size;
use oxiview_core::{TextStyle, UiError, View, component};
use oxiview_reactive::{
    ComputationKind, GraphSnapshot, ReactiveNodeId, Signal, TriggerEvent, TriggerKind, effect,
    signal,
};
use oxiview_style::{AppearanceMode, Edges, LayoutPatch, Length, StylePatch, linear::TypeRole};
use oxiview_widgets::{Button, ScrollArea, SplitPane};
use oxiview_widgets_extra::graph::{DagEdge, DagNode, DagNodeStatus, DagView};
use std::collections::HashMap;

const DEFAULT_TRIGGER_TRACE_CAPACITY: usize = 256;

pub(super) fn signals_tab(
    snapshot: Signal<InspectorSnapshot>,
    appearance: Signal<AppearanceMode>,
    callbacks: InspectorCallbacks,
) -> View {
    component(move || {
        let split_ratio = signal(0.58).map_err(reactive_err)?;
        let selected_id = signal::<Option<String>>(None).map_err(reactive_err)?;
        let dag_nodes = signal::<Vec<DagNode>>(Vec::new()).map_err(reactive_err)?;
        let dag_edges = signal::<Vec<DagEdge>>(Vec::new()).map_err(reactive_err)?;

        effect(move || {
            let snap = snapshot.get()?;
            let (nodes, edges) = build_dag(&snap.graph);
            dag_nodes.set_if_changed(nodes)?;
            dag_edges.set_if_changed(edges)?;
            Ok(())
        })
        .map_err(reactive_err)?;

        let bar = signals_toolbar(snapshot, callbacks);
        let graph_pane = clip_pane(
            DagView::reactive(dag_nodes, dag_edges)
                .selected_node(selected_id)
                .appearance(appearance)
                .show_minimap(false)
                .label("Signals dependency graph")
                .view(),
        );
        let details = signals_detail_pane(snapshot, selected_id);
        let split = SplitPane::horizontal(split_ratio, graph_pane, details)
            .min_first(220.0)
            .min_second(240.0)
            .label("Signals split")
            .view();

        Ok(flex_fill(column(0.0).child(bar).child(flex_fill(split))))
    })
}

fn signals_toolbar(snapshot: Signal<InspectorSnapshot>, callbacks: InspectorCallbacks) -> View {
    let trace_toggle = reactive_inline(move || {
        let active = snapshot
            .get()
            .map_err(reactive_err)?
            .trigger_trace_capacity
            .is_some();
        let cb = callbacks.clone();
        if active {
            Ok(
                Button::default().primary_view("Stop Trace", TextStyle::default(), move || {
                    cb.send_command(InspectorCommand::SetTriggerTrace(None));
                }),
            )
        } else {
            Ok(
                Button::default().view("Start Trace", TextStyle::default(), move || {
                    cb.send_command(InspectorCommand::SetTriggerTrace(Some(
                        DEFAULT_TRIGGER_TRACE_CAPACITY,
                    )));
                }),
            )
        }
    });

    let counts = reactive_inline(move || {
        let snap = snapshot.get().map_err(reactive_err)?;
        let memos = snap
            .graph
            .computations
            .iter()
            .filter(|c| c.kind == ComputationKind::Memo)
            .count();
        let effects = snap.graph.computations.len().saturating_sub(memos);
        Ok(row(6.0)
            .child(badge(
                format!("{} signals", snap.graph.signals.len()),
                false,
            ))
            .child(badge(format!("{memos} memos"), false))
            .child(badge(format!("{effects} effects"), false))
            .child(badge(
                format!("{} events", snap.trigger_trace.len()),
                snap.trigger_trace_capacity.is_some(),
            )))
    });

    toolbar("Signals toolbar").child(trace_toggle).child(counts)
}

fn signals_detail_pane(
    snapshot: Signal<InspectorSnapshot>,
    selected_id: Signal<Option<String>>,
) -> View {
    let content = reactive_view(move || {
        let snap = snapshot.get().map_err(reactive_err)?;
        let selected = selected_id.get().map_err(reactive_err)?;
        let names = node_name_map(&snap.graph);
        let detail_card = selected_node_card(&snap.graph, selected.as_deref(), &names);
        let trace_card = trigger_trace_card(&snap.trigger_trace, &names)?;
        Ok(column(12.0)
            .style_patch(padding_all(12.0))
            .child(detail_card)
            .child(flex_fill(trace_card)))
    });

    clip_pane(content)
}

fn selected_node_card(
    graph: &GraphSnapshot,
    selected: Option<&str>,
    names: &HashMap<ReactiveNodeId, String>,
) -> View {
    let mut panel = card("Node Details");
    if let Some(sig) = selected.and_then(|id| {
        graph
            .signals
            .iter()
            .find(|entry| entry.id.to_string() == id)
    }) {
        let label = sig
            .label
            .as_deref()
            .map_or_else(|| sig.id.to_string(), str::to_owned);
        let subs = format_id_list(&sig.subscribers, names);
        panel = panel
            .child(detail_row("Label", &label))
            .child(detail_row("Kind", "Signal"))
            .child(detail_row("Location", &sig.location.to_string()))
            .child(detail_row("Writes", &sig.writes.to_string()))
            .child(detail_row("Subscribers", &subs));
        return panel;
    }

    if let Some(comp) = selected.and_then(|id| {
        graph
            .computations
            .iter()
            .find(|entry| entry.id.to_string() == id)
    }) {
        let label = comp
            .label
            .as_deref()
            .map_or_else(|| comp.id.to_string(), str::to_owned);
        let kind = match comp.kind {
            ComputationKind::Memo => "Memo",
            ComputationKind::Effect => "Effect",
        };
        let deps = format_id_list(&comp.dependencies, names);
        panel = panel
            .child(detail_row("Label", &label))
            .child(detail_row("Kind", kind))
            .child(detail_row("Location", &comp.location.to_string()))
            .child(detail_row("Runs", &comp.runs.to_string()))
            .child(detail_row("Dependencies", &deps));
        return panel;
    }

    panel.child(ui_text(
        "Select a signal, memo, or effect in the graph.",
        TypeRole::BodySm,
        "inspector-text-muted",
    ))
}

fn trigger_trace_card(
    events: &[TriggerEvent],
    names: &HashMap<ReactiveNodeId, String>,
) -> Result<View, UiError> {
    let mut list = column(4.0);
    if events.is_empty() {
        list = list.child(ui_text(
            "No trigger events recorded. Enable Trace to capture updates.",
            TypeRole::BodySm,
            "inspector-text-muted",
        ));
    } else {
        for event in events.iter().rev().take(64) {
            list = list.child(trigger_event_row(event, names));
        }
    }
    let scroll = ScrollArea::default().vertical("Trigger trace", list)?;
    Ok(card("Trigger Trace").child(flex_fill(scroll)))
}

fn trigger_event_row(event: &TriggerEvent, names: &HashMap<ReactiveNodeId, String>) -> View {
    let kind = match event.kind {
        TriggerKind::SignalWrite => "write",
        TriggerKind::MemoRun => "memo",
        TriggerKind::EffectRun => "effect",
    };
    let target = event
        .label
        .as_deref()
        .map(str::to_owned)
        .or_else(|| names.get(&event.target).cloned())
        .unwrap_or_else(|| event.target.to_string());
    let summary = if event.causes.is_empty() {
        format!("#{} {kind} {target}", event.sequence)
    } else {
        let causes = format_id_list(&event.causes, names);
        format!("#{} {kind} {target} <- {causes}", event.sequence)
    };
    row(6.0)
        .theme_type("inspector-table-row")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                padding: Some(Edges::symmetric(Length::Points(6.0), Length::Points(4.0))),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(tabular_text(summary, "inspector-text-primary"))
}

fn detail_row(key: &str, value: &str) -> View {
    row(8.0)
        .child(ui_text(key, TypeRole::LabelSm, "inspector-text-secondary"))
        .child(tabular_text(value, "inspector-text-primary"))
}

fn build_dag(graph: &GraphSnapshot) -> (Vec<DagNode>, Vec<DagEdge>) {
    let mut nodes = Vec::with_capacity(graph.signals.len() + graph.computations.len());
    let mut edges = Vec::new();
    let card_size = Size::new(168.0, 56.0);

    for sig in &graph.signals {
        let title = sig
            .label
            .as_deref()
            .map_or_else(|| sig.id.to_string(), str::to_owned);
        nodes.push(DagNode {
            id: sig.id.to_string(),
            title,
            subtitle: Some("Signal".to_owned()),
            status: if sig.writes > 0 {
                DagNodeStatus::Success
            } else {
                DagNodeStatus::Idle
            },
            metric: Some(format!("{}w", sig.writes)),
            size: card_size,
        });
    }

    for comp in &graph.computations {
        let title = comp
            .label
            .as_deref()
            .map_or_else(|| comp.id.to_string(), str::to_owned);
        let subtitle = match comp.kind {
            ComputationKind::Memo => "Memo",
            ComputationKind::Effect => "Effect",
        };
        let status = if comp.failed {
            DagNodeStatus::Error
        } else if comp.runs > 0 {
            DagNodeStatus::Running
        } else {
            DagNodeStatus::Idle
        };
        let comp_id = comp.id.to_string();
        nodes.push(DagNode {
            id: comp_id.clone(),
            title,
            subtitle: Some(subtitle.to_owned()),
            status,
            metric: Some(format!("{}r", comp.runs)),
            size: card_size,
        });
        for dep in &comp.dependencies {
            edges.push(DagEdge {
                from: dep.to_string(),
                to: comp_id.clone(),
                label: None,
                active: comp.runs > 0,
            });
        }
    }

    (nodes, edges)
}

fn node_name_map(graph: &GraphSnapshot) -> HashMap<ReactiveNodeId, String> {
    let mut map = HashMap::new();
    for sig in &graph.signals {
        let name = sig
            .label
            .as_deref()
            .map_or_else(|| sig.id.to_string(), str::to_owned);
        map.insert(sig.id, name);
    }
    for comp in &graph.computations {
        let name = comp
            .label
            .as_deref()
            .map_or_else(|| comp.id.to_string(), str::to_owned);
        map.insert(comp.id, name);
    }
    map
}

fn format_id_list(ids: &[ReactiveNodeId], names: &HashMap<ReactiveNodeId, String>) -> String {
    if ids.is_empty() {
        return "none".to_owned();
    }
    ids.iter()
        .map(|id| names.get(id).cloned().unwrap_or_else(|| id.to_string()))
        .collect::<Vec<_>>()
        .join(", ")
}
