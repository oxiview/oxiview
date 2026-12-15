use super::{
    Action, FocusPolicy, InspectHighlight, InspectNodeKind, InspectOptions, NodeId, NodeSemantics,
    SemanticRole, UiTree, node,
};
use oxiview_base::{Color, Point, Rect, Size};
use oxiview_platform::{PointerButton, WindowEvent};
use oxiview_style::{
    Display, Edges, FlexDirection, LayoutStyle, Length, Overflow, Style, TrackSize,
};
use oxiview_window::FrameDemand;
use std::time::Duration;

fn fixed_style(width: f64, height: f64) -> Style {
    Style {
        layout: LayoutStyle {
            width: Length::Points(width),
            height: Length::Points(height),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

struct SampleTree {
    tree: UiTree,
    root: NodeId,
    grid: NodeId,
    button: NodeId,
    disabled_child: NodeId,
    scroll_box: NodeId,
    scrolled_item: NodeId,
    hidden_node: NodeId,
    viewport: Size,
}

fn build_nested_flex_grid_tree() -> SampleTree {
    let mut tree = UiTree::new().unwrap();
    let root = tree.root();
    tree.set_style(
        root,
        Style {
            layout: LayoutStyle {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                width: Length::Points(400.0),
                height: Length::Points(300.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        },
    )
    .unwrap();

    let grid = tree.append(root, sample_grid_style()).unwrap();
    tree.set_debug_name(grid, Some("card-grid".into())).unwrap();

    let button = tree
        .mount(
            grid,
            node()
                .style(fixed_style(80.0, 40.0))
                .theme_type("button")
                .repaint_boundary()
                .focusable(FocusPolicy::Tab)
                .semantics(
                    NodeSemantics::new(SemanticRole::Button, "Save changes").with_selected(true),
                ),
        )
        .unwrap();
    tree.register_action(button, Action::new("activate", "Activate"), |_, _, _| {})
        .unwrap();
    tree.set_activation_action(button, Some("activate".into()))
        .unwrap();

    let disabled_child = tree.append(grid, fixed_style(60.0, 30.0)).unwrap();
    tree.set_disabled(disabled_child, true).unwrap();

    let scroll_box = tree
        .append(
            root,
            Style {
                layout: LayoutStyle {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    width: Length::Points(200.0),
                    height: Length::Points(80.0),
                    ..LayoutStyle::default()
                },
                z_index: Some(1),
                ..Style::default()
            },
        )
        .unwrap();
    let scrolled_item = tree.append(scroll_box, fixed_style(180.0, 200.0)).unwrap();
    tree.set_scroll_content_extent(scroll_box, Size::new(200.0, 240.0))
        .unwrap();

    let hidden_node = tree
        .append(
            root,
            Style {
                layout: LayoutStyle {
                    display: Display::None,
                    ..LayoutStyle::default()
                },
                ..Style::default()
            },
        )
        .unwrap();

    let viewport = Size::new(400.0, 300.0);
    tree.layout(viewport).unwrap();
    tree.set_scroll_offset(scroll_box, Point::new(0.0, 25.0))
        .unwrap();
    tree.focus(button).unwrap();
    arm_pointer_press(&mut tree, button, viewport);
    let _scene = tree.paint(viewport, 1.0).unwrap();

    SampleTree {
        tree,
        root,
        grid,
        button,
        disabled_child,
        scroll_box,
        scrolled_item,
        hidden_node,
        viewport,
    }
}

fn arm_pointer_press(tree: &mut UiTree, target: NodeId, viewport: Size) {
    let bounds = tree.bounds(target).unwrap();
    let point = Point::new(bounds.origin().x() + 5.0, bounds.origin().y() + 5.0);
    tree.dispatch(
        &WindowEvent::PointerMoved {
            position: point,
            timestamp: Duration::from_millis(10),
        },
        viewport,
        |_, _, _| {},
    )
    .unwrap();
    tree.dispatch(
        &WindowEvent::PointerButton {
            button: PointerButton::Primary,
            pressed: true,
            position: point,
            timestamp: Duration::from_millis(20),
        },
        viewport,
        |_, _, _| {},
    )
    .unwrap();
}

fn sample_grid_style() -> Style {
    Style {
        layout: LayoutStyle {
            display: Display::Grid,
            width: Length::Points(200.0),
            height: Length::Points(120.0),
            margin: Edges {
                left: Length::Points(10.0),
                right: Length::Points(12.0),
                top: Length::Points(8.0),
                bottom: Length::Points(6.0),
            },
            border_width: Edges {
                left: 2.0,
                right: 2.0,
                top: 3.0,
                bottom: 3.0,
            },
            padding: Edges {
                left: Length::Points(5.0),
                right: Length::Points(7.0),
                top: Length::Points(4.0),
                bottom: Length::Points(6.0),
            },
            grid_template_columns: vec![TrackSize::Points(80.0), TrackSize::Points(80.0)],
            ..LayoutStyle::default()
        },
        overflow: Overflow::Clip,
        z_index: Some(10),
        opacity: 0.75,
        ..Style::default()
    }
}

#[test]
fn inspect_nested_flex_grid_tree_captures_paint_order_box_model_and_style() {
    let sample = build_nested_flex_grid_tree();
    let snapshot = sample.tree.inspect(InspectOptions::default());

    assert_eq!(snapshot.viewport, sample.viewport);
    assert_eq!(snapshot.diagnostics, sample.tree.diagnostics());
    assert!(snapshot.node(sample.hidden_node).is_none());

    let ids: Vec<NodeId> = snapshot.nodes.iter().map(|n| n.id).collect();
    assert_eq!(ids.first().copied(), Some(sample.root));
    let scroll_pos = ids.iter().position(|&id| id == sample.scroll_box).unwrap();
    let grid_pos = ids.iter().position(|&id| id == sample.grid).unwrap();
    assert!(scroll_pos < grid_pos);

    let grid = snapshot.node(sample.grid).unwrap();
    assert_eq!(grid.parent, Some(sample.root));
    assert_eq!(grid.depth, 1);
    assert_eq!(grid.kind, InspectNodeKind::Container);
    assert_eq!(grid.debug_name.as_deref(), Some("card-grid"));
    assert_eq!(
        grid.bounds,
        Rect::from_origin_size(Point::new(10.0, 8.0), Size::new(200.0, 120.0))
    );
    assert_eq!(
        grid.box_model.margin,
        Edges {
            left: 10.0,
            right: 12.0,
            top: 8.0,
            bottom: 6.0,
        }
    );
    assert_eq!(
        grid.box_model.border,
        Edges {
            left: 2.0,
            right: 2.0,
            top: 3.0,
            bottom: 3.0,
        }
    );
    assert_eq!(
        grid.box_model.padding,
        Edges {
            left: 5.0,
            right: 7.0,
            top: 4.0,
            bottom: 6.0,
        }
    );
    assert_eq!(
        grid.box_model.content,
        Rect::new(10.0 + 7.0, 8.0 + 7.0, 210.0 - 9.0, 128.0 - 9.0)
    );
    assert_eq!(grid.style.display, Display::Grid);
    assert_eq!(grid.style.width, Length::Points(200.0));
    assert_eq!(grid.style.height, Length::Points(120.0));
    assert_eq!(grid.style.overflow, Overflow::Clip);
    assert_eq!(grid.style.z_index, Some(10));
    assert!(!grid.style.repaint_boundary);
    assert!((grid.style.opacity - 0.75).abs() < 1e-9);
    assert_eq!(grid.scroll_offset, None);
}

#[test]
fn inspect_nested_flex_grid_tree_captures_semantics_state_scroll_and_options() {
    let sample = build_nested_flex_grid_tree();
    let snapshot = sample.tree.inspect(InspectOptions::default());

    let button = snapshot.node(sample.button).unwrap();
    assert_eq!(button.parent, Some(sample.grid));
    assert_eq!(button.depth, 2);
    assert_eq!(button.debug_name.as_deref(), Some("button"));
    assert_eq!(button.semantic_role, Some(SemanticRole::Button));
    assert_eq!(button.semantic_name.as_deref(), Some("Save changes"));
    assert!(button.style.repaint_boundary);
    assert!(button.focusable);
    assert!(button.state.hovered);
    assert!(button.state.pressed);
    assert!(button.state.focused);
    assert!(!button.state.disabled);
    assert!(button.state.selected);

    let disabled = snapshot.node(sample.disabled_child).unwrap();
    assert!(disabled.state.disabled);
    assert!(!disabled.focusable);

    let scroll = snapshot.node(sample.scroll_box).unwrap();
    assert_eq!(scroll.kind, InspectNodeKind::ScrollViewport);
    assert_eq!(scroll.scroll_offset, Some(Point::new(0.0, 25.0)));

    let scrolled = snapshot.node(sample.scrolled_item).unwrap();
    assert_eq!(
        scrolled.bounds,
        sample.tree.bounds(sample.scrolled_item).unwrap()
    );
    assert!(scrolled.bounds.origin().y() < scroll.bounds.origin().y());

    let with_hidden = sample
        .tree
        .inspect(InspectOptions::default().with_hidden(true));
    assert!(with_hidden.node(sample.hidden_node).is_some());

    let shallow = sample
        .tree
        .inspect(InspectOptions::default().with_max_depth(Some(1)));
    assert!(shallow.nodes.iter().all(|entry| entry.depth <= 1));
    assert!(shallow.node(sample.button).is_none());
}

#[test]
fn inspect_read_only_snapshot_leaves_layout_and_paint_counters_unchanged() {
    let mut tree = UiTree::new().unwrap();
    let root = tree.root();
    let child = tree.append(root, fixed_style(100.0, 50.0)).unwrap();
    let _leaf = tree.append(child, fixed_style(40.0, 20.0)).unwrap();
    let viewport = Size::new(320.0, 240.0);

    let before = tree.diagnostics();
    let _pre = tree.inspect(InspectOptions::default());
    assert_eq!(tree.diagnostics(), before);

    tree.layout(viewport).unwrap();
    let _scene = tree.paint(viewport, 1.0).unwrap();
    let committed = tree.diagnostics();
    assert!(committed.layout_passes > 0);
    assert!(committed.scene_builds > 0);
    assert!(committed.painted_nodes > 0);

    for _ in 0..5 {
        let snap = tree.inspect(InspectOptions::default());
        assert_eq!(snap.diagnostics, committed);
        let after = tree.diagnostics();
        assert_eq!(after.layout_passes, committed.layout_passes);
        assert_eq!(after.scene_builds, committed.scene_builds);
        assert_eq!(after.scene_updates, committed.scene_updates);
        assert_eq!(after.painted_nodes, committed.painted_nodes);
    }
    assert_eq!(tree.frame_demand(), FrameDemand::default());
}

#[test]
fn inspector_highlight_requests_one_frame_per_change_then_idles_and_adds_no_nodes() {
    let mut tree = UiTree::new().unwrap();
    let root = tree.root();
    let mut target_style = fixed_style(120.0, 60.0);
    target_style.background = Color::from_srgb([0.2, 0.3, 0.4, 1.0]);
    target_style.layout.margin = Edges::all(Length::Points(8.0));
    target_style.layout.padding = Edges::all(Length::Points(6.0));
    target_style.layout.border_width = Edges::all(2.0);
    let target = tree.append(root, target_style).unwrap();
    let viewport = Size::new(400.0, 300.0);

    let baseline_scene = tree.paint(viewport, 1.0).unwrap();
    let baseline_root_children = baseline_scene
        .scene
        .children(Some(baseline_scene.root))
        .unwrap()
        .len();
    let baseline_node_count = tree.len();
    assert_eq!(tree.frame_demand(), FrameDemand::default());

    tree.set_inspector_highlight(None);
    assert_eq!(tree.frame_demand(), FrameDemand::default());

    let highlight = InspectHighlight::new(target).with_label("box 120x60");
    tree.set_inspector_highlight(Some(highlight.clone()));
    assert!(tree.frame_demand().needs_paint);
    assert_eq!(tree.len(), baseline_node_count);
    assert_eq!(
        tree.inspect(InspectOptions::default()).nodes.len(),
        baseline_node_count
    );

    let highlighted_scene = tree.paint(viewport, 1.0).unwrap();
    assert_eq!(tree.frame_demand(), FrameDemand::default());
    let highlighted_root_children = highlighted_scene
        .scene
        .children(Some(highlighted_scene.root))
        .unwrap()
        .len();
    assert_eq!(highlighted_root_children, baseline_root_children + 1);

    tree.set_inspector_highlight(Some(highlight));
    assert_eq!(tree.frame_demand(), FrameDemand::default());

    tree.set_inspector_highlight(None);
    assert!(tree.frame_demand().needs_paint);
    let cleared_scene = tree.paint(viewport, 1.0).unwrap();
    assert_eq!(tree.frame_demand(), FrameDemand::default());
    let cleared_root_children = cleared_scene
        .scene
        .children(Some(cleared_scene.root))
        .unwrap()
        .len();
    assert_eq!(cleared_root_children, baseline_root_children);

    tree.set_inspector_highlight(None);
    assert_eq!(tree.frame_demand(), FrameDemand::default());
}

#[test]
fn inspect_hit_includes_non_interactive_nodes_and_active_highlight_preserves_app_hit_testing() {
    let mut tree = UiTree::new().unwrap();
    let root = tree.root();
    let interactive = tree.append(root, fixed_style(200.0, 200.0)).unwrap();
    let mut non_interactive_style = fixed_style(100.0, 100.0);
    non_interactive_style.hit_test = false;
    let non_interactive = tree.append(interactive, non_interactive_style).unwrap();

    let viewport = Size::new(300.0, 300.0);
    let _scene = tree.paint(viewport, 1.0).unwrap();

    let point_inside_inner = Point::new(50.0, 50.0);
    assert_eq!(
        tree.hit_test(point_inside_inner).unwrap(),
        Some(interactive)
    );
    assert_eq!(tree.inspect_hit(point_inside_inner), Some(non_interactive));
    assert_eq!(tree.inspect_hit(Point::new(f64::NAN, 10.0)), None);

    tree.set_inspector_highlight(Some(InspectHighlight::new(non_interactive)));
    let _highlighted = tree.paint(viewport, 1.0).unwrap();
    assert_eq!(
        tree.hit_test(point_inside_inner).unwrap(),
        Some(interactive)
    );
    assert_eq!(tree.inspect_hit(point_inside_inner), Some(non_interactive));

    let mut delivered = Vec::new();
    tree.dispatch(
        &WindowEvent::PointerButton {
            button: PointerButton::Primary,
            pressed: true,
            position: point_inside_inner,
            timestamp: Duration::from_millis(5),
        },
        viewport,
        |event, _, _| delivered.push(event.current_target),
    )
    .unwrap();
    assert!(delivered.contains(&interactive));
    assert!(!delivered.contains(&non_interactive));
}

#[test]
fn inspector_highlight_removed_target_skips_overlay_without_error() {
    let mut tree = UiTree::new().unwrap();
    let root = tree.root();
    let target = tree.append(root, fixed_style(80.0, 40.0)).unwrap();
    let viewport = Size::new(200.0, 200.0);

    let baseline = tree.paint(viewport, 1.0).unwrap();
    let baseline_children = baseline.scene.children(Some(baseline.root)).unwrap().len();

    tree.set_inspector_highlight(Some(InspectHighlight::new(target)));
    let with_highlight = tree.paint(viewport, 1.0).unwrap();
    assert_eq!(
        with_highlight
            .scene
            .children(Some(with_highlight.root))
            .unwrap()
            .len(),
        baseline_children + 1
    );

    tree.remove(target).unwrap();
    let after_remove = tree.paint(viewport, 1.0).unwrap();
    assert_eq!(
        after_remove
            .scene
            .children(Some(after_remove.root))
            .unwrap()
            .len(),
        baseline_children
    );
    assert_eq!(tree.frame_demand(), FrameDemand::default());
}
