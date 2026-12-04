//! Typed workflow nodes with retained controls and reversible wiring.
use super::*;
use oxiview::extra::*;
use oxiview::{NumberInput, Point, Size, Slider, Toggle, ToggleKind};
fn workflow(l: Locale) -> GraphDocument {
    let titles = [
        l.tr("Dataset Source", "数据源"),
        l.tr("Transform", "数据转换"),
        l.tr("Model Inference", "模型推理"),
        l.tr("Threshold Gate", "阈值门"),
        l.tr("Chart Sink", "图表输出"),
    ];
    let kinds = [
        PortType::Tensor,
        PortType::Tensor,
        PortType::Number,
        PortType::Boolean,
    ];
    let nodes = titles
        .into_iter()
        .enumerate()
        .map(|(i, title)| {
            let pos = [
                (24., 42.),
                (260., 42.),
                (496., 42.),
                (260., 232.),
                (496., 232.),
            ][i];
            let mut n = GraphNode::new(i.to_string(), title, Point::new(pos.0, pos.1))
                .size(Size::new(192., 156.))
                .accent_slot(i);
            if i > 0 {
                n = n.inputs(vec![GraphPort::new(
                    "in",
                    l.tr("Input", "输入"),
                    kinds[i - 1],
                )]);
            }
            if let Some(&kind) = kinds.get(i) {
                n = n.outputs(vec![GraphPort::new("out", l.tr("Output", "输出"), kind)]);
            }
            n
        })
        .collect();
    GraphDocument::new(
        nodes,
        (0..4)
            .map(|i| GraphWire::new(i.to_string(), "out", (i + 1).to_string(), "in"))
            .collect(),
    )
}
pub(super) fn page(s: &Studio, l: Locale) -> Ui {
    let history = GraphHistory::new(workflow(l)).map_err(err)?;
    let doc = history.document();
    let snap = state(true)?;
    let curve = state(EdgeCurve::Bezier)?;
    let camera = state(Viewport2D::default())?;
    let amount = state(50.)?;
    let threshold = state(0.65)?;
    let enabled = state(true)?;
    let bar = toolbar(l, &history, curve, snap, camera)?;
    let appearance = s.appearance_mode;
    let mods = s.modifiers;
    let surface = changing(
        move || snap.get(),
        move |snap| {
            Ok(host(
                NodeEditor::new(history.clone())
                    .viewport(camera)
                    .snap_grid(snap.then_some(12.))
                    .modifiers(mods)
                    .edge_curve(curve)
                    .appearance(appearance)
                    .show_toolbar(false)
                    .show_minimap(true)
                    .node_body(move |n| match n.id.as_str() {
                        "1" => Some(
                            Slider::new(amount, 0.0..=100.)
                                .label(l.tr("Gain", "增益"))
                                .view(),
                        ),
                        "2" => Some(Toggle::default().bound_view(
                            l.tr("Enabled", "启用"),
                            font(TypeRole::LabelSm),
                            ToggleKind::Switch,
                            enabled,
                        )),
                        "3" => Some(
                            NumberInput::new(threshold, 0.0..=1.)
                                .step(0.05)
                                .precision(2)
                                .label(l.tr("Threshold", "阈值"))
                                .view(font(TypeRole::BodySm)),
                        ),
                        _ => None,
                    })
                    .view(),
                420.,
            ))
        },
    );
    Ok(col(10.)
        .child(bar)
        .child(live(move || {
            doc.with(|d| {
                format!(
                    "{} {}   {} {}",
                    d.nodes().len(),
                    l.tr("nodes", "个节点"),
                    d.wires().len(),
                    l.tr("wires", "条连线")
                )
            })
        }))
        .child(surface))
}

fn toolbar(
    l: Locale,
    history: &GraphHistory,
    curve: Signal<EdgeCurve>,
    snap: Signal<bool>,
    camera: Signal<Viewport2D>,
) -> Ui {
    let doc = history.document();
    let undo = history.clone();
    let redo = history.clone();
    let disconnect = history.clone();
    Ok(wall(8.)
        .child(
            button(l.tr("Undo", "撤销"), move || {
                undo.undo();
            })
            .bind_disabled({
                let can = history.can_undo();
                move || Ok(!can.get()?)
            }),
        )
        .child(
            button(l.tr("Redo", "重做"), move || {
                redo.redo();
            })
            .bind_disabled({
                let can = history.can_redo();
                move || Ok(!can.get()?)
            }),
        )
        .child(button(
            l.tr("Disconnect last wire", "断开末端连线"),
            move || {
                if let Ok(mut next) = doc.get()
                    && next.disconnect_wire(next.wires().len().saturating_sub(1))
                {
                    disconnect.commit(next);
                }
            },
        ))
        .child(routing(curve, l)?)
        .child(Toggle::default().bound_view(
            l.tr("Snap 12pt", "吸附 12pt"),
            font(TypeRole::LabelSm),
            ToggleKind::Switch,
            snap,
        ))
        .child(button(l.tr("Reset Camera", "重置相机"), move || {
            let _ = camera.set(Viewport2D::default());
        }))
        .child(live(move || Ok(camera.get()?.format_percent()))))
}
