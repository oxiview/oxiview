//! Rendering dependencies in topological pipeline order.
use super::*;
use oxiview::extra::*;

pub(super) fn page(s: &Studio, l: Locale) -> Ui {
    let labels = stage_labels(l);
    let pipeline = |fail| {
        labels
            .iter()
            .enumerate()
            .map(|(i, &n)| {
                DagNode::new(n, n).status(match i {
                    6 if fail => DagNodeStatus::Error,
                    7 => DagNodeStatus::Warning,
                    5 => DagNodeStatus::Running,
                    _ => DagNodeStatus::Success,
                })
            })
            .collect()
    };
    let nodes = state(pipeline(false))?;
    let failed: Vec<_> = pipeline(true);
    let initial = pipeline(false);
    let edges = state(
        [
            (0, 1),
            (1, 2),
            (1, 3),
            (2, 4),
            (3, 4),
            (4, 5),
            (5, 6),
            (5, 7),
            (6, 8),
            (7, 8),
        ]
        .map(|(a, b)| DagEdge::new(labels[a], labels[b]).active(a == 5))
        .to_vec(),
    )?;
    let direction = state(DagDirection::LeftToRight)?;
    let curve = state(EdgeCurve::Bezier)?;
    let selected = state(None)?;
    let bar = wall(8.)
        .child(choice(
            l.tr("Direction", "方向"),
            direction,
            [
                (DagDirection::LeftToRight, l.tr("Left to right", "从左到右")),
                (DagDirection::TopToBottom, l.tr("Top to bottom", "从上到下")),
            ],
            210.,
        )?)
        .child(routing(curve, l)?)
        .child(button(
            l.tr("Simulate Failure", "模拟故障"),
            move || {
                let _ = nodes.set(failed.clone());
            },
        ))
        .child(button(
            l.tr("Reset Pipeline", "重置流水线"),
            move || {
                let _ = nodes.set(initial.clone());
            },
        ));
    Ok(col(10.)
        .child(bar)
        .child(host(
            DagView::reactive(nodes, edges)
                .direction(direction)
                .edge_curve(curve)
                .appearance(s.appearance_mode)
                .selected_node(selected)
                .highlight_lineage(true)
                .show_minimap(true)
                .show_hud(true)
                .view(),
            420.,
        ))
        .child(live(move || {
            Ok(if let Some(id) = selected.get()? {
                describe_lineage(l, &id, &labels, &edges.get()?)
            } else {
                l.tr(
                    "Select a stage to inspect its lineage.",
                    "选择阶段查看上下游节点。",
                )
                .into()
            })
        })))
}

fn stage_labels(l: Locale) -> [&'static str; 9] {
    [
        l.tr("Input Dispatch", "输入分发"),
        l.tr("Signal Flush", "信号刷新"),
        l.tr("Style Resolve", "样式解析"),
        l.tr("Taffy Layout", "Taffy 布局"),
        l.tr("Overlay Place", "浮层定位"),
        l.tr("Scene Encode", "场景编码"),
        "Vello GPU",
        "Vello CPU",
        l.tr("Display Present", "画面呈现"),
    ]
}

fn describe_lineage(l: Locale, id: &str, labels: &[&str], edges: &[DagEdge]) -> String {
    let lineage = dag_lineage(id, edges);
    // Stages are already in topological order. Among the highlighted
    // relatives, ancestors precede the selection and descendants follow it.
    let (before, after) = labels.split_at(labels.iter().position(|&n| n == id).unwrap_or(0));
    let names = |group: &[&str]| {
        group
            .iter()
            .copied()
            .filter(|&n| n != id && lineage.contains(n))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "{}: {}\n{}: {}",
        l.tr("Upstream", "上游"),
        names(before),
        l.tr("Downstream", "下游"),
        names(after)
    )
}
