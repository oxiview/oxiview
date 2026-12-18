//! Elements tab: searchable retained UI tree, box-model readout, properties table, and picker.

use super::{
    InspectorCommand, InspectorSnapshot,
    theme::{
        badge, card, clip_pane, column, flex_fill, padding_all, row, tabular_text, text_style,
        toolbar, ui_text,
    },
    view::InspectorCallbacks,
};
use oxiview_base::{CornerRadii, Rect};
use oxiview_core::{
    BoxModel, InspectHighlight, InspectNode, NodeId, NodeSemantics, SemanticRole, TextStyle,
    UiError, View, component, node,
};
use oxiview_reactive::{Signal, effect, signal, untrack};
use oxiview_style::{
    Alignment, Edges, LayoutPatch, Length, Position, StylePatch, linear::TypeRole,
};
use oxiview_widgets::{
    Button, RowOrderChange, ScrollArea, SplitPane, TableColumn, TableViewport, TextField, TreeNode,
    TreeView, VirtualTable,
};
use std::{
    cell::Cell,
    collections::{BTreeSet, HashMap},
    rc::Rc,
};

pub(super) fn elements_tab(
    snapshot: Signal<InspectorSnapshot>,
    callbacks: InspectorCallbacks,
) -> View {
    component(move || {
        let query = signal(String::new()).map_err(reactive_err)?;
        let split_ratio = signal(0.46).map_err(reactive_err)?;
        let initial_selected = untrack(|| snapshot.get())
            .map_err(reactive_err)?
            .selected_node;
        let selected_node = signal(initial_selected).map_err(reactive_err)?;

        sync_external_selection(snapshot, selected_node)?;

        let bar = elements_toolbar(snapshot, query, callbacks.clone());
        let left = elements_tree_pane(snapshot, query, selected_node, callbacks.clone());
        let right = elements_detail_pane(snapshot, selected_node);

        let split = SplitPane::horizontal(split_ratio, left, right)
            .min_first(200.0)
            .min_second(260.0)
            .label("Elements split")
            .view();

        Ok(flex_fill(column(0.0).child(bar).child(flex_fill(split))))
    })
}

fn sync_external_selection(
    snapshot: Signal<InspectorSnapshot>,
    selected_node: Signal<Option<NodeId>>,
) -> Result<(), UiError> {
    effect(move || {
        let snap = snapshot.get()?;
        if snap.selected_node.is_some() {
            selected_node.set_if_changed(snap.selected_node)?;
        }
        Ok(())
    })
    .map_err(reactive_err)?;
    Ok(())
}

fn elements_toolbar(
    snapshot: Signal<InspectorSnapshot>,
    query: Signal<String>,
    callbacks: InspectorCallbacks,
) -> View {
    let field = TextField::new("")
        .with_placeholder("Filter nodes...")
        .bound_view("Filter nodes", TextStyle::default(), query)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                width: Some(Length::Points(220.0)),
                ..Default::default()
            },
            ..Default::default()
        });

    let pick_area = reactive_inline(move || {
        let active = snapshot.get().map_err(reactive_err)?.pick_mode;
        let cb = callbacks.clone();
        if active {
            Ok(
                Button::default().primary_view("Picking…", TextStyle::default(), move || {
                    cb.send_command(InspectorCommand::SetPickMode(false));
                }),
            )
        } else {
            Ok(
                Button::default().view("Pick Element", TextStyle::default(), move || {
                    cb.send_command(InspectorCommand::SetPickMode(true));
                }),
            )
        }
    });

    let count_area = reactive_inline(move || {
        let snap = snapshot.get().map_err(reactive_err)?;
        Ok(badge(format!("{} nodes", snap.ui.nodes.len()), false))
    });

    toolbar("Elements toolbar")
        .child(pick_area)
        .child(field)
        .child(count_area)
}

fn elements_tree_pane(
    snapshot: Signal<InspectorSnapshot>,
    query: Signal<String>,
    selected_node: Signal<Option<NodeId>>,
    callbacks: InspectorCallbacks,
) -> View {
    let content = reactive_view(move || {
        let snap = snapshot.get().map_err(reactive_err)?;
        let filter = query.get().map_err(reactive_err)?;
        let selected_id = untrack(|| selected_node.get()).map_err(reactive_err)?;
        let nodes = &snap.ui.nodes;
        if nodes.is_empty() {
            return Ok(column(6.0).style_patch(padding_all(12.0)).child(ui_text(
                "No UI nodes captured yet.",
                TypeRole::BodySm,
                "inspector-text-muted",
            )));
        }
        let (roots, expanded) = build_tree_nodes(nodes, &filter);
        let initial_index = selected_id.and_then(|id| nodes.iter().position(|n| n.id == id));
        let selected_idx = signal(initial_index).map_err(reactive_err)?;
        let ids: Rc<Vec<NodeId>> = Rc::new(nodes.iter().map(|n| n.id).collect());
        let cb = callbacks.clone();

        effect(move || {
            let idx = selected_idx.get()?;
            let next_id = idx.and_then(|i| ids.get(i).copied());
            let changed = selected_node.set_if_changed(next_id)?;
            if changed {
                cb.send_command(InspectorCommand::Highlight(
                    next_id.map(InspectHighlight::new),
                ));
            }
            Ok(())
        })
        .map_err(reactive_err)?;

        Ok(flex_fill(
            TreeView::new(roots, selected_idx)
                .default_expanded(expanded)
                .row_height(26.0)
                .label("Elements tree")
                .view(TextStyle::default()),
        ))
    });

    clip_pane(content)
}

fn elements_detail_pane(
    snapshot: Signal<InspectorSnapshot>,
    selected_node: Signal<Option<NodeId>>,
) -> View {
    let content = reactive_view(move || {
        let snap = snapshot.get().map_err(reactive_err)?;
        let chosen = selected_node
            .get()
            .map_err(reactive_err)?
            .and_then(|id| snap.ui.node(id))
            .or_else(|| snap.ui.nodes.first());

        let Some(target) = chosen else {
            return Ok(column(8.0).style_patch(padding_all(12.0)).child(ui_text(
                "Select a node to inspect its box model and properties.",
                TypeRole::BodySm,
                "inspector-text-muted",
            )));
        };

        let box_card = box_model_card(target);
        let props_card = properties_table_card(target, &snap)?;
        Ok(column(12.0)
            .style_patch(padding_all(12.0))
            .child(box_card)
            .child(flex_fill(props_card)))
    });

    clip_pane(content)
}

fn box_model_card(target: &InspectNode) -> View {
    let m = target.box_model;
    let (x, y, w, h) = rect_geom(target.bounds);
    let header = format!(
        "{} — {w:.0}×{h:.0} @ ({x:.0}, {y:.0})",
        node_display_label(target)
    );
    card("Box Model")
        .semantics(NodeSemantics::new(SemanticRole::Region, "Box Model"))
        .child(tabular_text(header, "inspector-text-secondary"))
        .child(box_band(
            "margin",
            format_edges(m.margin),
            "inspector-box-margin",
            box_band(
                "border",
                format_edges(m.border),
                "inspector-box-border",
                box_band(
                    "padding",
                    format_edges(m.padding),
                    "inspector-box-padding",
                    box_content_band(m),
                ),
            ),
        ))
}

fn box_band(name: &str, values: String, theme_type: &str, inner: View) -> View {
    column(4.0)
        .theme_type(theme_type)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                padding: Some(Edges::symmetric(Length::Points(8.0), Length::Points(4.0))),
                border_width: Some(Edges::all(1.0)),
                ..Default::default()
            },
            border_radii: Some(CornerRadii::uniform(4.0)),
            ..Default::default()
        })
        .child(
            row(8.0)
                .child(ui_text(name, TypeRole::CaptionXs, theme_type))
                .child(tabular_text(values, theme_type)),
        )
        .child(inner)
}

fn box_content_band(model: BoxModel) -> View {
    let (x, y, w, h) = rect_geom(model.content);
    let summary = format!("content {w:.1}×{h:.1} @ ({x:.1}, {y:.1})");
    row(4.0)
        .theme_type("inspector-box-content")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                padding: Some(Edges::symmetric(Length::Points(8.0), Length::Points(4.0))),
                border_width: Some(Edges::all(1.0)),
                ..Default::default()
            },
            border_radii: Some(CornerRadii::uniform(4.0)),
            ..Default::default()
        })
        .child(tabular_text(summary, "inspector-box-content"))
}

fn properties_table_card(target: &InspectNode, snap: &InspectorSnapshot) -> Result<View, UiError> {
    let rows = Rc::new(property_rows(target, snap));
    let mut table = VirtualTable::new(26.0, 24.0, 2, 0).map_err(collection_err)?;
    table
        .set_columns([
            TableColumn {
                key: 0,
                width: 136.0,
            },
            TableColumn {
                key: 1,
                width: 260.0,
            },
        ])
        .map_err(collection_err)?;
    table
        .set_rows(0..rows.len() as u64, 0, RowOrderChange::DataUpdate)
        .map_err(collection_err)?;

    let header_id = Rc::new(Cell::new(None));
    let header_handle = Rc::clone(&header_id);
    let header = node()
        .theme_type("inspector-table-header")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                height: Some(Length::Points(24.0)),
                position: Some(Position::Relative),
                border_width: Some(Edges {
                    top: 0.0,
                    right: 0.0,
                    bottom: 1.0,
                    left: 0.0,
                }),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_mount(move |id| header_handle.set(Some(id)));

    let area = ScrollArea::default();
    let body = node().on_setup(move |tree, id| {
        let head = header_id.get().ok_or(UiError::StaleNode)?;
        tree.set_scroll_content_extent(id, table.total_size())?;
        let rows = Rc::clone(&rows);
        tree.add_scroll_listener(id, move |state, tree| {
            table
                .reconcile(
                    tree,
                    id,
                    head,
                    TableViewport {
                        offset: state.offset,
                        size: state.viewport,
                    },
                    |item| {
                        let (label, theme_type) = match item.row {
                            None => (
                                if item.column == 0 {
                                    "Property".to_owned()
                                } else {
                                    "Value".to_owned()
                                },
                                "inspector-text-secondary",
                            ),
                            Some((_, row_idx)) => rows.get(row_idx).map_or_else(
                                || (String::new(), "inspector-text-muted"),
                                |(key, value)| {
                                    if item.column == 0 {
                                        ((*key).to_owned(), "inspector-text-secondary")
                                    } else {
                                        (value.clone(), "inspector-text-primary")
                                    }
                                },
                            ),
                        };
                        row(0.0)
                            .theme_type("inspector-table-row")
                            .style_patch(StylePatch {
                                layout: LayoutPatch {
                                    padding: Some(Edges::symmetric(
                                        Length::Points(8.0),
                                        Length::Points(2.0),
                                    )),
                                    align_items: Some(Alignment::Center),
                                    ..Default::default()
                                },
                                ..Default::default()
                            })
                            .child(
                                oxiview_core::text(label, text_style(TypeRole::BodySm))
                                    .theme_type(theme_type),
                            )
                    },
                )
                .map_err(collection_err)?;
            Ok(())
        })
    });

    let scroll = area.virtual_vertical("Properties table", body)?;
    Ok(card("Properties").child(header).child(flex_fill(scroll)))
}

fn property_rows(target: &InspectNode, snap: &InspectorSnapshot) -> Vec<(&'static str, String)> {
    let s = target.style;
    let flags = format_state_flags(target);
    let (bx, by, bw, bh) = rect_geom(target.bounds);
    vec![
        ("kind", target.kind.as_str().to_owned()),
        (
            "debug_name",
            target.debug_name.clone().unwrap_or_else(|| "—".to_owned()),
        ),
        (
            "semantic_role",
            target
                .semantic_role
                .as_ref()
                .map_or_else(|| "—".to_owned(), |r| format!("{r:?}")),
        ),
        (
            "semantic_name",
            target
                .semantic_name
                .clone()
                .unwrap_or_else(|| "—".to_owned()),
        ),
        ("bounds", format!("{bw:.1}×{bh:.1} @ ({bx:.1}, {by:.1})")),
        ("display", format!("{:?}", s.display)),
        ("flex_direction", format!("{:?}", s.flex_direction)),
        ("width", format!("{:?}", s.width)),
        ("height", format!("{:?}", s.height)),
        ("overflow", format!("{:?}", s.overflow)),
        (
            "z_index",
            s.z_index
                .map_or_else(|| "auto".to_owned(), |z| z.to_string()),
        ),
        ("repaint_boundary", s.repaint_boundary.to_string()),
        ("opacity", format!("{:.2}", s.opacity)),
        ("state", flags),
        ("focusable", target.focusable.to_string()),
        (
            "scroll_offset",
            target.scroll_offset.map_or_else(
                || "—".to_owned(),
                |pt| format!("({:.1}, {:.1})", pt.x(), pt.y()),
            ),
        ),
        (
            "layout_passes",
            snap.ui.diagnostics.layout_passes.to_string(),
        ),
        ("scene_builds", snap.ui.diagnostics.scene_builds.to_string()),
    ]
}

fn build_tree_nodes(
    nodes: &[InspectNode],
    filter: &str,
) -> (Vec<TreeNode<usize>>, BTreeSet<usize>) {
    let query = filter.trim().to_lowercase();
    let index_by_id: HashMap<NodeId, usize> = nodes
        .iter()
        .enumerate()
        .map(|(idx, item)| (item.id, idx))
        .collect();
    let mut children_map: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut root_indices = Vec::new();
    for (idx, item) in nodes.iter().enumerate() {
        if let Some(parent_idx) = item.parent.and_then(|pid| index_by_id.get(&pid).copied()) {
            children_map.entry(parent_idx).or_default().push(idx);
        } else {
            root_indices.push(idx);
        }
    }

    let mut include = vec![query.is_empty(); nodes.len()];
    if !query.is_empty() {
        for (idx, item) in nodes.iter().enumerate() {
            if matches_filter(item, &query) {
                let mut cursor = Some(idx);
                while let Some(cur) = cursor {
                    if include[cur] {
                        break;
                    }
                    include[cur] = true;
                    cursor = nodes[cur]
                        .parent
                        .and_then(|pid| index_by_id.get(&pid).copied());
                }
            }
        }
    }

    let mut expanded = BTreeSet::new();
    let roots = root_indices
        .into_iter()
        .filter(|&idx| include[idx])
        .map(|idx| build_subtree(idx, nodes, &children_map, &include, &mut expanded))
        .collect();
    (roots, expanded)
}

fn build_subtree(
    idx: usize,
    nodes: &[InspectNode],
    children_map: &HashMap<usize, Vec<usize>>,
    include: &[bool],
    expanded: &mut BTreeSet<usize>,
) -> TreeNode<usize> {
    let item = &nodes[idx];
    let mut tree_node = TreeNode::new(idx, node_display_label(item));
    let (_, _, w, h) = rect_geom(item.bounds);
    if w > 0.0 || h > 0.0 {
        tree_node = tree_node.badge(format!("{w:.0}×{h:.0}"));
    }
    if let Some(kids) = children_map.get(&idx) {
        let mut built = Vec::new();
        for &child_idx in kids {
            if include[child_idx] {
                built.push(build_subtree(
                    child_idx,
                    nodes,
                    children_map,
                    include,
                    expanded,
                ));
            }
        }
        if !built.is_empty() {
            expanded.insert(idx);
            tree_node = tree_node.children(built);
        }
    }
    tree_node
}

fn node_display_label(item: &InspectNode) -> String {
    match (&item.debug_name, &item.semantic_name) {
        (Some(debug), Some(sem)) if debug != sem => format!("{debug} \"{sem}\""),
        (Some(debug), _) => debug.clone(),
        (None, Some(sem)) => format!("{} \"{sem}\"", item.kind.as_str()),
        (None, None) => item.kind.as_str().to_owned(),
    }
}

fn matches_filter(item: &InspectNode, query: &str) -> bool {
    item.kind.as_str().contains(query)
        || item
            .debug_name
            .as_deref()
            .is_some_and(|name| name.to_lowercase().contains(query))
        || item
            .semantic_name
            .as_deref()
            .is_some_and(|name| name.to_lowercase().contains(query))
}

fn format_edges(edges: Edges<f64>) -> String {
    format!(
        "{:.0} {:.0} {:.0} {:.0}",
        edges.top, edges.right, edges.bottom, edges.left
    )
}

fn format_state_flags(target: &InspectNode) -> String {
    let mut parts = Vec::new();
    if target.state.hovered {
        parts.push("hovered");
    }
    if target.state.pressed {
        parts.push("pressed");
    }
    if target.state.focused {
        parts.push("focused");
    }
    if target.state.disabled {
        parts.push("disabled");
    }
    if target.state.selected {
        parts.push("selected");
    }
    if parts.is_empty() {
        "default".to_owned()
    } else {
        parts.join(", ")
    }
}

pub(super) fn reactive_view(build: impl Fn() -> Result<View, UiError> + 'static) -> View {
    // A virtual scroll body has no intrinsic height. Its rebuilt pane must
    // share the host's remaining space before rows can be materialized.
    reactive_container(flex_fill(column(0.0)), move || build().map(flex_fill))
}

pub(super) fn reactive_inline(build: impl Fn() -> Result<View, UiError> + 'static) -> View {
    reactive_container(row(0.0), build)
}

fn reactive_container(
    container: View,
    build: impl Fn() -> Result<View, UiError> + 'static,
) -> View {
    container.on_binding(move |host, sender| {
        let scope_slot = std::cell::RefCell::new(None::<oxiview_reactive::Scope>);
        effect(move || {
            let _ = scope_slot.borrow_mut().take();
            let scope = oxiview_reactive::Scope::new()?;
            let mut built = None;
            scope.run(|| {
                built = Some(
                    build().map_err(|e| oxiview_reactive::ReactiveError::User(e.to_string()))?,
                );
                Ok(())
            })?;
            *scope_slot.borrow_mut() = Some(scope);
            let Some(view) = built else {
                return Ok(());
            };
            sender
                .update(host, move |tree| match tree.clear(host) {
                    Ok(()) => tree.mount(host, view).map(|_| ()),
                    Err(UiError::StaleNode) => Ok(()),
                    Err(err) => Err(err),
                })
                .map_err(|e| oxiview_reactive::ReactiveError::User(e.to_string()))
        })
        .map(|_| ())
        .map_err(reactive_err)
    })
}

pub(super) fn reactive_err(error: impl std::fmt::Display) -> UiError {
    UiError::View(error.to_string())
}

fn rect_geom(rect: Rect) -> (f64, f64, f64, f64) {
    let [left, top, right, bottom] = rect.edges();
    (left, top, (right - left).max(0.0), (bottom - top).max(0.0))
}

fn collection_err(error: oxiview_widgets::CollectionError) -> UiError {
    UiError::View(error.to_string())
}
