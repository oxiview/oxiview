//! Layered placement, workflow invariants and dispatched retained editor interactions.
#![cfg(feature = "graph")]
use oxiview_base::{PathCommand, Point, Size};
use oxiview_core::{NodeId, UiTree};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey, PointerButton, WindowEvent};
use oxiview_reactive::signal;
use oxiview_widgets::{Slider, Toggle, ToggleKind};
use oxiview_widgets_extra::{Viewport2D, graph::*};
use std::{collections::BTreeSet, time::Duration};

type Test = Result<(), Box<dyn std::error::Error>>;
const SIZE: Size = Size::new(800., 480.);
fn topology() -> (Vec<DagNode>, Vec<DagEdge>) {
    let nodes = ["a", "b", "c", "d", "x"]
        .map(|s| DagNode::new(s, s))
        .to_vec();
    let edges = [("a", "b"), ("a", "c"), ("b", "d"), ("c", "d")]
        .map(|(a, b)| DagEdge::new(a, b))
        .to_vec();
    (nodes, edges)
}
#[test]
fn diamond_is_layered_centered_and_deterministic() {
    let (nodes, edges) = topology();
    for d in [DagDirection::LeftToRight, DagDirection::TopToBottom] {
        let l = compute_dag_layout(&nodes, &edges, d, 60., 20.);
        let pos = |id: &str| {
            let p = l.positions[id].origin();
            match d {
                DagDirection::LeftToRight => (p.x(), p.y()),
                DagDirection::TopToBottom => (p.y(), p.x()),
            }
        };
        assert!(pos("a").0 < pos("b").0 && pos("b").0 < pos("d").0);
        assert_eq!(pos("b").0, pos("c").0);
        assert_eq!(pos("d").1, (pos("b").1 + pos("c").1) * 0.5);
        assert_eq!(l, compute_dag_layout(&nodes, &edges, d, 60., 20.));
        for r in l.positions.values() {
            let [x, y, u, b] = r.edges();
            let [l, t, right, bottom] = l.bounds.edges();
            assert!(x >= l && y >= t && u <= right && b <= bottom);
        }
    }
    assert_eq!(
        dag_lineage("b", &edges),
        ["a", "b", "d"].map(String::from).into()
    );
}
#[test]
fn cyclic_and_degenerate_layouts_finish_in_both_directions() {
    let (nodes, mut edges) = topology();
    edges.extend([
        DagEdge::new("d", "a"),
        DagEdge::new("a", "a"),
        DagEdge::new("unknown", "b"),
    ]);
    for d in [DagDirection::LeftToRight, DagDirection::TopToBottom] {
        let layout = compute_dag_layout(&nodes, &edges, d, f64::NAN, -1.);
        assert_eq!(layout.positions.len(), nodes.len());
        assert!(layout.bounds.edges().iter().all(|n| n.is_finite()));
        assert!(
            compute_dag_layout(&[], &edges, d, 0., 0.)
                .positions
                .is_empty()
        );
    }
}
fn workflow() -> GraphDocument {
    let node = |id, x, t| {
        GraphNode::new(id, id, Point::new(x, 72.))
            .inputs(vec![GraphPort::new("in", "Input", t)])
            .outputs(vec![GraphPort::new("out", "Output", PortType::Number)])
    };
    GraphDocument::new(
        vec![
            node("a", 24., PortType::Number),
            node("b", 360., PortType::Any),
            node("c", 24., PortType::Text),
        ],
        vec![],
    )
}
#[test]
fn typed_wiring_replaces_single_input_and_rejects_cycles() {
    let mut doc = workflow();
    assert!(!doc.connect("a", "out", "c", "in"));
    assert!(!doc.connect("a", "in", "b", "in"));
    assert!(!doc.connect("missing", "out", "b", "in"));
    assert!(!doc.connect("a", "out", "a", "in"));
    assert!(doc.connect("a", "out", "b", "in"));
    assert!(!doc.connect("a", "out", "b", "in"));
    assert!(!doc.connect("b", "out", "a", "in"));
    assert!(doc.connect("c", "out", "b", "in"));
    assert_eq!(doc.wires(), &[GraphWire::new("c", "out", "b", "in")]);
    assert_eq!(doc.disconnect_port("c", "out"), 1);
    let ids = BTreeSet::from(["a".into(), "b".into()]);
    doc.move_nodes(&ids, Point::new(14., 7.), Some(12.));
    assert_eq!(
        doc.input_port_world_pos("a", "in"),
        Some(Point::new(36., 128.))
    );
    assert_eq!(
        doc.output_port_world_pos("b", "out"),
        Some(Point::new(596., 128.))
    );
    doc.connect("a", "out", "b", "in");
    doc.remove_nodes(&ids);
    assert!(doc.wires().is_empty());
    assert_eq!(doc.nodes().len(), 1);
}
#[test]
fn history_branches_and_caps_at_sixty_four_gestures() -> Test {
    let h = GraphHistory::new(workflow())?;
    let ids = BTreeSet::from(["a".into()]);
    for _ in 0..65 {
        let mut d = h.document().get()?;
        d.move_nodes(&ids, Point::new(1., 0.), None);
        h.commit(d);
    }
    for _ in 0..64 {
        assert!(h.undo());
    }
    assert!(!h.can_undo().get()?);
    assert!(h.can_redo().get()?);
    assert!(h.redo());
    let old = h.document().get()?;
    h.commit(old.clone());
    assert!(h.can_redo().get()?);
    let mut next = old.clone();
    next.remove_nodes(&ids);
    h.commit(next);
    assert!(!h.redo());
    assert!(h.undo());
    assert_eq!(h.document().get()?, old);
    Ok(())
}
#[test]
fn both_routes_share_hit_and_render_geometry() {
    let a = Point::new(0., 0.);
    let b = Point::new(160., 80.);
    for curve in [EdgeCurve::Bezier, EdgeCurve::Orthogonal] {
        assert!(hit_test_edge(Point::new(80., 40.), a, b, curve, 1.));
        assert!(!hit_test_edge(Point::new(4., 75.), a, b, curve, 2.));
        let path = edge_path(a, b, curve, DagDirection::TopToBottom).expect("finite path");
        assert!(matches!(
            path.commands().first(),
            Some(PathCommand::MoveTo(_))
        ));
        assert!(hit_test_edge(a, a, a, curve, 1.));
        assert!(!hit_test_edge(a, a, b, curve, f64::NAN));
    }
}
fn press(t: &mut UiTree, x: f64, y: f64, pressed: bool) -> Test {
    t.dispatch(
        &WindowEvent::PointerButton {
            position: Point::new(x, y),
            pressed,
            button: PointerButton::Primary,
            timestamp: Duration::ZERO,
        },
        SIZE,
        |_, _, _| {},
    )?;
    Ok(())
}
fn click(t: &mut UiTree, x: f64, y: f64) -> Test {
    press(t, x, y, true)?;
    press(t, x, y, false)
}
fn moved(t: &mut UiTree, x: f64, y: f64) -> Test {
    t.dispatch(
        &WindowEvent::PointerMoved {
            position: Point::new(x, y),
            timestamp: Duration::ZERO,
        },
        SIZE,
        |_, _, _| {},
    )?;
    Ok(())
}
fn find(t: &UiTree, id: NodeId, label: &str) -> Option<NodeId> {
    if t.semantics(id)
        .ok()
        .flatten()
        .is_some_and(|s| s.label == label)
    {
        return Some(id);
    }
    t.children(id)
        .ok()?
        .iter()
        .find_map(|child| find(t, *child, label))
}
fn editor_doc() -> GraphDocument {
    let mut d = workflow();
    d.remove_nodes(&["c".into()].into());
    d
}
#[test]
fn mounted_editor_drag_preserves_bodies_and_coalesces_history() -> Test {
    let mut t = UiTree::new()?;
    t.layout(SIZE)?;
    let h = GraphHistory::new(editor_doc())?;
    let selected = signal(BTreeSet::new())?;
    let mods = signal(KeyModifiers::default())?;
    let value = signal(0.)?;
    let checked = signal(false)?;
    let editor = NodeEditor::new(h.clone())
        .viewport(signal(Viewport2D::default())?)
        .selected_nodes(selected)
        .modifiers(mods)
        .show_toolbar(false)
        .show_minimap(false)
        .node_body(move |n| {
            Some(if n.id == "a" {
                Slider::new(value, 0.0..=1.0).label("Weight").view()
            } else {
                Toggle::default().view(
                    "Enabled",
                    Default::default(),
                    ToggleKind::Switch,
                    false,
                    move |v| {
                        let _ = checked.set(v);
                    },
                )
            })
        })
        .view();
    let root = t.mount(t.root(), editor)?;
    let slider = find(&t, root, "Weight").ok_or("slider missing")?;
    click(&mut t, 150., 148.)?;
    assert!(value.get()? > 0.3);
    click(&mut t, 382., 148.)?;
    assert!(checked.get()?);
    click(&mut t, 60., 85.)?;
    mods.set(KeyModifiers {
        shift: true,
        ..Default::default()
    })?;
    click(&mut t, 400., 85.)?;
    mods.set(Default::default())?;
    assert_eq!(selected.get()?.len(), 2);
    t.flush_updates(SIZE, |_, _, _| {})?;
    let card = t.style(find(&t, root, "a").ok_or("missing selected card")?)?;
    assert_eq!(card.layout.border_width, oxiview_style::Edges::all(1.));
    assert!(
        card.box_shadow
            .iter()
            .any(|shadow| shadow.inset && shadow.spread == 1.5)
    );
    press(&mut t, 60., 85., true)?;
    moved(&mut t, 70., 95.)?;
    moved(&mut t, 87., 101.)?;
    assert!(!h.can_undo().get()?);
    press(&mut t, 87., 101., false)?;
    assert_eq!(h.document().get()?.nodes()[0].origin, Point::new(48., 84.));
    assert_eq!(h.document().get()?.nodes()[1].origin, Point::new(384., 84.));
    assert_eq!(find(&t, root, "Weight"), Some(slider));
    assert!(h.undo());
    assert_eq!(h.document().get()?, editor_doc());
    assert!(!h.undo());
    Ok(())
}
#[test]
fn mounted_ports_latch_drag_cancel_and_delete_picked_wire() -> Test {
    let mut t = UiTree::new()?;
    t.layout(SIZE)?;
    let h = GraphHistory::new(editor_doc())?;
    let root = t.mount(
        t.root(),
        NodeEditor::new(h.clone())
            .viewport(signal(Viewport2D::default())?)
            .show_toolbar(false)
            .view(),
    )?;
    click(&mut t, 241., 116.)?;
    click(&mut t, 367., 116.)?;
    assert_eq!(h.document().get()?.wires().len(), 1);
    click(&mut t, 460., 116.)?;
    assert!(h.document().get()?.wires().is_empty());
    press(&mut t, 241., 116., true)?;
    moved(&mut t, 360., 116.)?;
    press(&mut t, 367., 116., false)?;
    assert_eq!(h.document().get()?.wires().len(), 1);
    click(&mut t, 300., 116.)?;
    assert!(t.invoke_action(root, "delete")?);
    assert!(h.document().get()?.wires().is_empty());
    click(&mut t, 241., 116.)?;
    click(&mut t, 320., 240.)?;
    click(&mut t, 367., 116.)?;
    assert!(h.document().get()?.wires().is_empty());
    Ok(())
}
#[test]
fn mounted_dag_selection_and_direction_update() -> Test {
    let mut t = UiTree::new()?;
    t.layout(SIZE)?;
    let (nodes, edges) = topology();
    let nodes = signal(nodes)?;
    let dir = signal(DagDirection::LeftToRight)?;
    let selected = signal(None)?;
    let activated = signal(String::new())?;
    let root = t.mount(
        t.root(),
        DagView::reactive(nodes, signal(edges)?)
            .selected_node(selected)
            .direction(dir)
            .viewport(signal(Viewport2D::default())?)
            .on_activate_node(move |s| {
                let _ = activated.set(s);
            })
            .view(),
    )?;
    let b = find(&t, root, "b").ok_or("card missing")?;
    let before = t.bounds(b)?;
    t.focus(b)?;
    assert!(t.invoke_action(b, "activate")?);
    assert_eq!(selected.get()?.as_deref(), Some("b"));
    assert_eq!(activated.get()?, "b");
    dir.set(DagDirection::TopToBottom)?;
    t.flush_updates(SIZE, |_, _, _| {})?;
    assert_ne!(t.bounds(b)?, before);
    key(
        &mut t,
        KeyCode::Escape,
        LogicalKey::Named(KeyCode::Escape),
        Default::default(),
    )?;
    assert_eq!(selected.get()?, None);
    nodes.set(vec![])?;
    t.flush_updates(SIZE, |_, _, _| {})?;
    assert!(find(&t, root, "b").is_none());
    Ok(())
}
fn key(t: &mut UiTree, code: KeyCode, logical: LogicalKey, modifiers: KeyModifiers) -> Test {
    for pressed in [true, false] {
        t.dispatch(
            &WindowEvent::Key {
                code,
                logical: logical.clone(),
                modifiers,
                pressed,
                repeat: false,
                timestamp: Duration::ZERO,
            },
            SIZE,
            |_, _, _| {},
        )?;
    }
    Ok(())
}

#[test]
fn editor_shortcuts_and_pointer_camera_share_the_live_document() -> Test {
    let mut tree = UiTree::new()?;
    tree.layout(SIZE)?;
    let h = GraphHistory::new(editor_doc())?;
    let camera = signal(Viewport2D::default())?;
    let root = tree.mount(
        tree.root(),
        NodeEditor::new(h.clone()).viewport(camera).view(),
    )?;
    click(&mut tree, 70., 87.)?;
    key(
        &mut tree,
        KeyCode::Backspace,
        LogicalKey::Named(KeyCode::Backspace),
        Default::default(),
    )?;
    assert_eq!(h.document().get()?.nodes().len(), 1);
    let canvas = find(&tree, root, "Workflow editor").ok_or("missing canvas")?;
    tree.focus(canvas)?;
    for meta in [false, true] {
        key(
            &mut tree,
            KeyCode::KeyZ,
            LogicalKey::Character("z".into()),
            KeyModifiers {
                meta,
                control: !meta,
                ..Default::default()
            },
        )?;
        assert_eq!(h.document().get()?.nodes().len(), 2);
        key(
            &mut tree,
            KeyCode::KeyZ,
            LogicalKey::Character("Z".into()),
            KeyModifiers {
                meta,
                control: !meta,
                shift: true,
                ..Default::default()
            },
        )?;
        assert_eq!(h.document().get()?.nodes().len(), 1);
    }
    let p = Point::new(300., 260.);
    moved(&mut tree, p.x(), p.y())?;
    tree.dispatch(
        &WindowEvent::Wheel {
            position: p,
            delta_x: 0.,
            delta_y: -10.,
            timestamp: Duration::ZERO,
        },
        SIZE,
        |_, _, _| {},
    )?;
    assert!(camera.get()?.zoom() > 1.);
    key(
        &mut tree,
        KeyCode::Digit0,
        LogicalKey::Character("0".into()),
        Default::default(),
    )?;
    let expected = Viewport2D::fit_bounds(h.document().get()?.world_bounds(), SIZE, 20., 0.2..=4.);
    assert_eq!(camera.get()?, expected);
    let before = camera.get()?;
    click(&mut tree, 680., 425.)?;
    assert_ne!(camera.get()?, before);
    Ok(())
}
#[test]
fn dag_initial_fit_keeps_the_top_row_below_the_zoom_controls() -> Test {
    let mut tree = UiTree::new()?;
    tree.layout(SIZE)?;
    let nodes = (0..15)
        .map(|n| DagNode::new(n.to_string(), format!("Task {n}")))
        .collect();
    let edges = (0..10)
        .map(|n| DagEdge::new(n.to_string(), (n + 5).to_string()))
        .collect();
    let selected = signal(None)?;
    let root = tree.mount(
        tree.root(),
        DagView::new(nodes, edges)
            .show_minimap(false)
            .selected_node(selected)
            .view(),
    )?;
    tree.flush_updates(SIZE, |_, _, _| {})?;
    let controls = find(&tree, root, "Graph tools").ok_or("missing zoom controls")?;
    let [_, _, right, bottom] = tree.bounds(controls)?.edges();
    click(&mut tree, right - 8., bottom + 1.)?;
    assert_eq!(selected.get()?, None, "a card straddled the toolbar edge");
    click(&mut tree, right - 8., bottom + 40.)?;
    assert_eq!(selected.get()?.as_deref(), Some("0"));
    Ok(())
}

#[test]
fn dag_initial_fit_handles_late_data_and_preserves_focus_on_status_change() -> Test {
    let mut tree = UiTree::new()?;
    tree.layout(SIZE)?;
    let nodes = signal(vec![])?;
    let selected = signal(None)?;
    let root = tree.mount(
        tree.root(),
        DagView::reactive(nodes, signal(vec![DagEdge::new("a", "b")])?)
            .selected_node(selected)
            .show_minimap(false)
            .show_hud(false)
            .view(),
    )?;
    nodes.set(vec![DagNode::new("a", "Alpha"), DagNode::new("b", "Beta")])?;
    tree.flush_updates(SIZE, |_, _, _| {})?;
    let a = find(&tree, root, "Alpha").ok_or("missing Alpha")?;
    click(&mut tree, 100., 230.)?;
    assert_eq!(selected.get()?.as_deref(), Some("a"));
    tree.focus(a)?;
    key(
        &mut tree,
        KeyCode::ArrowRight,
        LogicalKey::Named(KeyCode::ArrowRight),
        Default::default(),
    )?;
    let b = find(&tree, root, "Beta").ok_or("missing Beta")?;
    assert_eq!(tree.focused_node(), Some(b));
    assert_eq!(selected.get()?.as_deref(), Some("b"));
    nodes.update(|v| v[1].status = DagNodeStatus::Running)?;
    tree.flush_updates(SIZE, |_, _, _| {})?;
    assert_eq!(find(&tree, root, "Beta"), Some(b));
    assert_eq!(tree.focused_node(), Some(b));
    Ok(())
}

#[test]
fn dag_arrow_selection_can_synchronously_filter_the_graph() -> Test {
    let mut tree = UiTree::new()?;
    tree.layout(SIZE)?;
    let nodes = signal(vec![DagNode::new("a", "a"), DagNode::new("b", "b")])?;
    let edges = signal(vec![DagEdge::new("a", "b")])?;
    let selected = signal(None)?;
    let root = tree.mount(
        tree.root(),
        DagView::reactive(nodes, edges)
            .direction(signal(DagDirection::LeftToRight)?)
            .selected_node(selected)
            .view(),
    )?;
    oxiview_reactive::effect(move || {
        if selected.get()?.as_deref() == Some("b") {
            edges.set(vec![])?;
            nodes.set(vec![DagNode::new("b", "b")])?;
        }
        Ok(())
    })?;
    tree.focus(find(&tree, root, "a").ok_or("missing source")?)?;
    key(
        &mut tree,
        KeyCode::ArrowRight,
        LogicalKey::Named(KeyCode::ArrowRight),
        Default::default(),
    )?;
    tree.flush_updates(SIZE, |_, _, _| {})?;
    assert_eq!(selected.get()?.as_deref(), Some("b"));
    assert!(find(&tree, root, "a").is_none());
    assert_eq!(
        tree.focused_node(),
        Some(find(&tree, root, "b").ok_or("missing target")?)
    );
    Ok(())
}

#[test]
fn history_rejected_writes_leave_undo_and_redo_retryable() -> Test {
    let history = GraphHistory::new(workflow())?;
    history.commit(editor_doc());
    history.document().with(|_| assert!(!history.undo()))?;
    assert!(history.can_undo().get()? && !history.can_redo().get()?);
    assert_eq!(history.document().get()?, editor_doc());
    assert!(history.undo());
    assert_eq!(history.document().get()?, workflow());
    history.document().with(|_| assert!(!history.redo()))?;
    assert!(!history.can_undo().get()? && history.can_redo().get()?);
    assert!(history.redo());
    assert_eq!(history.document().get()?, editor_doc());
    Ok(())
}

#[test]
fn editor_wire_geometry_tracks_selection_camera_and_document_changes() -> Test {
    let mut tree = UiTree::new()?;
    tree.layout(SIZE)?;
    let mut doc = editor_doc();
    assert!(doc.connect("a", "out", "b", "in"));
    let history = GraphHistory::new(doc.clone())?;
    let camera = signal(Viewport2D::default())?;
    tree.mount(
        tree.root(),
        NodeEditor::new(history.clone())
            .viewport(camera)
            .show_toolbar(false)
            .show_minimap(false)
            .view(),
    )?;
    let start = doc
        .output_port_world_pos("a", "out")
        .ok_or("missing output")?;
    assert_eq!(wire_stroke(&mut tree)?, (start, 1.5));
    click(&mut tree, 300., 116.)?;
    assert_eq!(wire_stroke(&mut tree)?, (start, 3.));
    let pan = Viewport2D::new(Point::new(16., 12.), 1.);
    camera.set(pan)?;
    assert_eq!(wire_stroke(&mut tree)?, (pan.world_to_view(start), 3.));
    doc.move_nodes(&BTreeSet::from(["a".into()]), Point::new(10., 20.), None);
    let moved = doc
        .output_port_world_pos("a", "out")
        .ok_or("missing moved output")?;
    history.commit(doc);
    assert_eq!(wire_stroke(&mut tree)?, (pan.world_to_view(moved), 3.));
    Ok(())
}

fn wire_stroke(tree: &mut UiTree) -> Result<(Point, f64), Box<dyn std::error::Error>> {
    use oxiview_scene::{NodeKind, Primitive};
    tree.flush_updates(SIZE, |_, _, _| {})?;
    let painted = tree.paint(SIZE, 1.)?;
    let mut pending = vec![painted.root];
    while let Some(id) = pending.pop() {
        if let NodeKind::Draw(Primitive::StrokePath(path, stroke, _)) = painted.scene.content(id)?
            && let Some(PathCommand::MoveTo(start)) = path.commands().first()
        {
            return Ok((*start, stroke.width));
        }
        pending.extend(painted.scene.children(Some(id))?);
    }
    Err("missing wire stroke".into())
}
