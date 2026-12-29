//! Exercises scene composition, clip ancestry, and retained transforms.

use super::*;
use crate::ui::{
    PointerEventKind,
    composition::{CompositeStyle, place_transform},
};
use oxiview_base::Color;
use oxiview_platform::WindowEvent;
use oxiview_scene::{Clip, EncodedNode, ResolvedClip};
use oxiview_style::{
    Length, Overflow, Position, Style,
    motion::{Easing, MotionSpec},
};
use std::time::Duration;

#[path = "composition_tests/boundaries.rs"]
mod boundaries;
#[path = "composition_tests/origin.rs"]
mod origin;
#[path = "composition_tests/repeating.rs"]
mod repeating;

const VIEWPORT: Size = Size::new(200.0, 120.0);
fn red() -> Color {
    Color::from_rgba8(255, 0, 0, 255)
}

fn blue() -> Color {
    Color::from_rgba8(0, 0, 255, 255)
}

fn absolute(x: f64, y: f64, w: f64, h: f64) -> Style {
    let mut style = Style::default();
    style.layout.position = Position::Absolute;
    style.layout.inset.left = Length::Points(x);
    style.layout.inset.top = Length::Points(y);
    style.layout.width = Length::Points(w);
    style.layout.height = Length::Points(h);
    style
}

fn shift(x: f64, y: f64) -> Affine {
    Affine::new([1.0, 0.0, 0.0, 1.0, x, y])
}

fn scale(value: f64) -> Affine {
    Affine::new([value, 0.0, 0.0, value, 0.0, 0.0])
}

fn group(tree: &UiTree, id: NodeId) -> SceneNodeId {
    tree.visual
        .paint_cache
        .as_ref()
        .unwrap()
        .groups
        .get(id.slot)
        .unwrap()
        .placement
        .node
}

type ColorDraw = (Color, Affine, Vec<ResolvedClip>, Vec<f64>);

fn color_draws(snapshot: &PaintedScene) -> Vec<ColorDraw> {
    let mut result = Vec::new();
    let mut opacities = Vec::new();
    for node in snapshot.scene.encode(snapshot.root).unwrap().nodes {
        match node {
            EncodedNode::BeginOpacity(opacity) => opacities.push(opacity),
            EncodedNode::EndOpacity => {
                opacities.pop();
            }
            EncodedNode::Draw {
                primitive: Primitive::Fill(_, _, Brush::Solid(color)),
                transform,
                clips,
            } if color == red() || color == blue() => {
                result.push((color, transform, clips, opacities.clone()));
            }
            _ => {}
        }
    }
    assert!(opacities.is_empty());
    result
}

#[test]
fn batched_context_moves_match_a_full_scene_build() {
    let mut tree = UiTree::new().unwrap();
    let mut wrapper = absolute(5.0, 5.0, 80.0, 80.0);
    wrapper.overflow = Overflow::Clip;
    let outer = tree.append(tree.root(), wrapper.clone()).unwrap();
    let inner = tree.append(outer, wrapper).unwrap();
    let mut leaf = absolute(0.0, 0.0, 30.0, 30.0);
    leaf.z_index = Some(-1);
    leaf.background = red();
    tree.append(inner, leaf.clone()).unwrap();
    leaf.z_index = Some(1);
    leaf.background = blue();
    tree.append(tree.root(), leaf).unwrap();
    tree.paint(VIEWPORT, 1.0).unwrap();
    let before = tree.diagnostics();

    tree.set_composite(inner, shift(1.0, 2.0), 0.4).unwrap();
    tree.set_composite(outer, shift(2.0, 3.0), 0.6).unwrap();
    let nested = tree.paint(VIEWPORT, 1.0).unwrap();
    tree.clear_composite(outer).unwrap();
    let lifted = tree.paint(VIEWPORT, 1.0).unwrap();
    assert_eq!(tree.diagnostics().scene_builds, before.scene_builds);
    assert_eq!(
        tree.diagnostics().paint_node_visits,
        before.paint_node_visits
    );

    tree.dirty_paint();
    assert_eq!(tree.paint(VIEWPORT, 1.0).unwrap().scene, lifted.scene);
    tree.set_composite(outer, shift(2.0, 3.0), 0.6).unwrap();
    tree.dirty_paint();
    assert_eq!(tree.paint(VIEWPORT, 1.0).unwrap().scene, nested.scene);
}

#[test]
fn growing_and_shrinking_custom_paint_preserves_its_scope_and_old_snapshots() {
    let mut tree = UiTree::new().unwrap();
    let mut panel = absolute(4., 6., 40., 24.);
    panel.overflow = Overflow::Clip;
    let id = tree.append(tree.root(), panel).unwrap();
    let paint = |ink| {
        Primitive::Fill(
            Rect::new(0., 0., 48., 24.),
            CornerRadii::default(),
            Brush::Solid(ink),
        )
    };
    tree.set_content(id, vec![paint(red())]).unwrap();
    let first = tree.paint(VIEWPORT, 1.).unwrap();
    let scope = tree.painted_content_node(id).unwrap();
    let before = tree.diagnostics();
    for count in [3, 2, 5, 1] {
        tree.set_content(id, vec![paint(blue()); count]).unwrap();
        let frame = tree.paint(VIEWPORT, 1.).unwrap();
        assert_eq!(tree.painted_content_node(id), Some(scope));
        let children = frame.scene.children(Some(scope)).unwrap();
        assert_eq!(children.len(), count);
        for &child in children {
            assert_eq!(
                frame.scene.content(child).unwrap(),
                &NodeKind::Draw(paint(blue()))
            );
        }
    }
    assert_eq!(tree.diagnostics().scene_builds, before.scene_builds);
    let original = first.scene.children(Some(scope)).unwrap();
    assert_eq!(original.len(), 1);
    assert_eq!(
        first.scene.content(original[0]).unwrap(),
        &NodeKind::Draw(paint(red()))
    );
    tree.set_content(id, vec![]).unwrap();
    tree.paint(VIEWPORT, 1.).unwrap();
    assert!(tree.painted_content_node(id).is_none());
}

#[test]
fn samples_update_only_stable_scene_groups_and_keep_previous_snapshots() {
    let mut tree = UiTree::new().unwrap();
    let parent = tree
        .append(tree.root(), absolute(5.0, 5.0, 60.0, 40.0))
        .unwrap();
    let child = tree
        .append(parent, absolute(10.0, 5.0, 20.0, 20.0))
        .unwrap();
    let sibling = tree
        .append(tree.root(), absolute(90.0, 0.0, 20.0, 20.0))
        .unwrap();
    tree.set_content(
        child,
        vec![Primitive::Fill(
            Rect::new(0.0, 0.0, 10.0, 10.0),
            CornerRadii::default(),
            Brush::Solid(red()),
        )],
    )
    .unwrap();
    let initial = tree.paint(VIEWPORT, 1.5).unwrap();
    let parent_group = group(&tree, parent);
    let child_group = group(&tree, child);
    let sibling_group = group(&tree, sibling);
    let content = tree.painted_content_node(child).unwrap();
    let before = tree.diagnostics();
    for (step, opacity) in [0.75, 0.5, 0.25, 1.0].into_iter().enumerate() {
        let transform = shift(step as f64 * 4.0 + 10.0, 3.0);
        tree.set_composite(parent, transform, opacity).unwrap();
        let snapshot = tree.paint(VIEWPORT, 1.5).unwrap();
        assert_eq!(group(&tree, parent), parent_group);
        assert_eq!(group(&tree, child), child_group);
        assert_eq!(group(&tree, sibling), sibling_group);
        assert_eq!(tree.painted_content_node(child), Some(content));
        assert_eq!(
            snapshot.scene.content(parent_group).unwrap(),
            &NodeKind::Composite {
                transform,
                opacity,
                blend_mode: oxiview_scene::BlendMode::Normal,
            },
        );
        for handle in [content, sibling_group] {
            assert!(std::ptr::eq(
                initial.scene.content(handle).unwrap(),
                snapshot.scene.content(handle).unwrap(),
            ));
        }
        let draws = color_draws(&snapshot);
        assert_eq!(
            draws[0].1,
            shift(15.0, 10.0).then(transform).then(scale(1.5))
        );
    }
    tree.clear_composite(parent).unwrap();
    let cleared = tree.paint(VIEWPORT, 1.5).unwrap();
    assert_eq!(cleared.scene, initial.scene);
    assert_eq!(group(&tree, parent), parent_group);
    assert_eq!(
        tree.diagnostics(),
        crate::UiDiagnostics {
            scene_updates: before.scene_updates + 5,
            ..before
        },
    );
}

#[test]
fn nested_affines_clips_scroll_and_z_order_share_paint_and_hit_geometry() {
    let mut tree = UiTree::new().unwrap();
    let root = tree.root();
    let mut root_style = tree.style(root).unwrap().clone();
    root_style.overflow = Overflow::Clip;
    root_style.hit_test = false;
    tree.set_style(root, root_style).unwrap();
    let mut parent_style = absolute(20.0, 20.0, 40.0, 40.0);
    parent_style.border_radii = CornerRadii::uniform(5.0);
    let parent = tree.append(root, parent_style).unwrap();
    tree.set_scroll_content_extent(parent, Size::new(40.0, 100.0))
        .unwrap();
    let mut child_style = absolute(20.0, 11.0, 30.0, 15.0);
    child_style.z_index = Some(9);
    child_style.background = red();
    let child = tree.append(parent, child_style).unwrap();
    let mut sibling_style = absolute(12.0, 10.0, 130.0, 60.0);
    sibling_style.z_index = Some(1);
    sibling_style.background = blue();
    let sibling = tree.append(root, sibling_style.clone()).unwrap();
    tree.layout(VIEWPORT).unwrap();
    tree.set_scroll_offset(parent, Point::new(0.0, 12.0))
        .unwrap();
    let initial = tree.paint(VIEWPORT, 2.0).unwrap();
    assert_eq!(tree.hit_test(Point::new(42.0, 28.0)).unwrap(), Some(child));
    assert_eq!(
        color_draws(&initial)
            .iter()
            .map(|draw| draw.0)
            .collect::<Vec<_>>(),
        [blue(), red()]
    );

    let parent_affine = scale(2.0).then(shift(16.0, 0.0));
    let child_affine = Affine::new([0.0, 1.0, -1.0, 0.0, 24.0, 0.0]);
    tree.set_composite(parent, parent_affine, 0.5).unwrap();
    tree.set_composite(child, child_affine, 0.4).unwrap();
    let snapshot = tree.paint(VIEWPORT, 2.0).unwrap();
    let draws = color_draws(&snapshot);
    assert_eq!((draws[0].0, draws[1].0), (red(), blue()));
    assert_eq!(draws[0].3, [0.5, 0.4]);
    assert!(draws[1].3.is_empty());
    let point = Point::new(110.0, 26.0);
    let origin = tree.bounds(child).unwrap().origin();
    assert_eq!(origin, Point::new(40.0, 19.0));
    assert_eq!(
        draws[0]
            .1
            .transform_point(Point::new(origin.x() + 4.0, origin.y() + 7.0)),
        scale(2.0).transform_point(point),
    );
    assert_eq!(
        draws[0].2,
        [
            ResolvedClip {
                shape: Clip::RoundedRect(Rect::new(0.0, 0.0, 200.0, 120.0), CornerRadii::default(),),
                transform: scale(2.0),
            },
            ResolvedClip {
                shape: Clip::RoundedRect(
                    tree.scroll_viewport_bounds(parent).unwrap(),
                    CornerRadii::uniform(5.0),
                ),
                transform: place_transform(parent_affine, Point::new(20.0, 20.0)).then(scale(2.0)),
            },
        ],
    );
    assert_eq!(tree.hit_test(point).unwrap(), Some(sibling));
    sibling_style.hit_test = false;
    tree.set_style(sibling, sibling_style).unwrap();
    assert_eq!(tree.hit_test(point).unwrap(), Some(child));
    assert_eq!(tree.hit_test(Point::new(120.0, 26.0)).unwrap(), None);
    assert_eq!(
        tree.hit_test(Point::new(114.0, 22.0)).unwrap(),
        None,
        "rounded scroll corner"
    );

    assert_composed_pointer_route(&mut tree, point, [child, parent, root]);

    tree.set_composite(parent, scale(0.0), 1.0).unwrap();
    tree.paint(VIEWPORT, 2.0).unwrap();
    assert_eq!(tree.hit_test(point).unwrap(), None);
    tree.set_composite(parent, parent_affine, 0.0).unwrap();
    tree.paint(VIEWPORT, 2.0).unwrap();
    assert_eq!(tree.hit_test(point).unwrap(), Some(child));
}

fn assert_composed_pointer_route(
    tree: &mut UiTree,
    point: Point,
    [child, parent, root]: [NodeId; 3],
) {
    let mut deliveries = Vec::new();
    tree.dispatch(
        &WindowEvent::PointerMoved {
            position: point,
            timestamp: Duration::ZERO,
        },
        VIEWPORT,
        |event, _, _| {
            if event.kind == PointerEventKind::Move {
                deliveries.push((event.current_target, event.position, event.local_position));
            }
        },
    )
    .unwrap();
    assert_eq!(
        deliveries,
        [
            (child, point, Point::new(4.0, 7.0)),
            (parent, point, Point::new(37.0, 3.0)),
            (root, point, point),
        ]
    );
}

#[test]
fn samples_and_overrides_survive_visibility_rebuilds_and_device_scale_changes() {
    let mut tree = UiTree::new().unwrap();
    let mut style = absolute(20.0, 10.0, 24.0, 20.0);
    style.transform = shift(2.0, 0.0);
    style.opacity = 0.8;
    style.background = red();
    let node = tree.append(tree.root(), style).unwrap();
    let first = tree.paint(VIEWPORT, 1.0).unwrap();
    tree.set_style_composite_sample(
        node,
        Some(CompositeStyle {
            transform: shift(6.0, 0.0),
            opacity: 0.6,
            scale: 1.0,
        }),
    )
    .unwrap();
    tree.set_composite(node, shift(18.0, 0.0), 0.4).unwrap();
    let explicit = tree.paint(VIEWPORT, 1.0).unwrap();
    assert_eq!(color_draws(&explicit)[0].1, shift(18.0, 0.0));
    let before = tree.diagnostics();
    tree.set_style_composite_sample(
        node,
        Some(CompositeStyle {
            transform: shift(8.0, 0.0),
            opacity: 0.5,
            scale: 1.0,
        }),
    )
    .unwrap();
    assert!(!tree.visual.paint_dirty);
    assert_eq!(tree.diagnostics(), before);
    tree.clear_composite(node).unwrap();
    assert_eq!(color_draws(&tree.paint(VIEWPORT, 1.0).unwrap())[0].3, [0.5]);

    tree.set_visible(node, false).unwrap();
    assert!(color_draws(&tree.paint(VIEWPORT, 2.0).unwrap()).is_empty());
    tree.set_composite(node, shift(35.0, 0.0), 0.2).unwrap();
    assert!(!tree.visual.paint_dirty);
    assert_ne!(tree.hit_test(Point::new(57.0, 12.0)).unwrap(), Some(node));
    tree.set_visible(node, true).unwrap();
    for factor in [2.0, 1.25, 2.0] {
        let rebuilt = tree.paint(VIEWPORT, factor).unwrap();
        assert_eq!(
            color_draws(&rebuilt)[0].1,
            shift(35.0, 0.0).then(scale(factor))
        );
        let before = tree.diagnostics();
        tree.set_composite(node, shift(36.0, 0.0), 0.3).unwrap();
        let updated = tree.paint(VIEWPORT, factor).unwrap();
        assert_eq!(
            color_draws(&updated)[0].1,
            shift(36.0, 0.0).then(scale(factor))
        );
        assert_eq!(tree.diagnostics().scene_builds, before.scene_builds);
        assert_eq!(tree.diagnostics().layout_passes, before.layout_passes);
        tree.set_composite(node, shift(35.0, 0.0), 0.2).unwrap();
    }
    tree.clear_composite(node).unwrap();
    tree.set_style_composite_sample(node, None).unwrap();
    assert_eq!(tree.paint(VIEWPORT, 1.0).unwrap().scene, first.scene);

    assert_eq!(
        tree.set_composite(node, Affine::IDENTITY, f64::NAN),
        Err(UiError::Scene(oxiview_scene::Error::InvalidOpacity))
    );
    assert_eq!(
        tree.set_composite(node, shift(f64::INFINITY, 0.0), 1.0),
        Err(UiError::Scene(oxiview_scene::Error::InvalidTransform))
    );
    assert!(!tree.visual.paint_dirty);
    let foreign = UiTree::new().unwrap();
    assert_eq!(
        tree.clear_composite(foreign.root()),
        Err(UiError::ForeignNode)
    );
    tree.set_composite(node, shift(40.0, 0.0), 0.3).unwrap();
    tree.remove(node).unwrap();
    assert_eq!(tree.clear_composite(node), Err(UiError::StaleNode));
    let replacement = tree
        .append(tree.root(), absolute(20.0, 10.0, 24.0, 20.0))
        .unwrap();
    let _ = tree.paint(VIEWPORT, 1.0).unwrap();
    assert_eq!(
        tree.hit_test(Point::new(22.0, 12.0)).unwrap(),
        Some(replacement)
    );
    assert_eq!(color_draws(&explicit)[0].3, [0.4]);
}

#[test]
fn opacity_transition_keeps_the_explicit_transform_until_cleared() {
    let mut tree = UiTree::new().unwrap();
    let mut style = absolute(20.0, 10.0, 24.0, 20.0);
    style.transform = shift(5.0, 0.0);
    style.opacity = 0.75;
    style.background = red();
    let node = tree.append(tree.root(), style.clone()).unwrap();
    tree.set_composite(node, shift(25.0, 0.0), 0.375).unwrap();
    tree.paint(VIEWPORT, 1.0).unwrap();

    style.opacity = 0.25;
    tree.transition_style(
        node,
        style,
        MotionSpec::Timed {
            duration: Duration::from_millis(100),
            easing: Easing::Linear,
        },
    )
    .unwrap();
    tree.advance_style_transitions(Duration::ZERO).unwrap();
    tree.advance_style_transitions(Duration::from_millis(50))
        .unwrap();
    assert!(!tree.visual.paint_dirty);
    let masked = color_draws(&tree.paint(VIEWPORT, 1.0).unwrap());
    assert_eq!(
        (masked[0].1, masked[0].3.as_slice()),
        (shift(25.0, 0.0), &[0.375][..])
    );

    tree.clear_composite(node).unwrap();
    let animated = color_draws(&tree.paint(VIEWPORT, 1.0).unwrap());
    assert_eq!(
        (animated[0].1, animated[0].3.as_slice()),
        (shift(5.0, 0.0), &[0.5][..])
    );
    tree.advance_style_transitions(Duration::from_millis(100))
        .unwrap();
    let finished = color_draws(&tree.paint(VIEWPORT, 1.0).unwrap());
    assert_eq!(
        (finished[0].1, finished[0].3.as_slice()),
        (shift(5.0, 0.0), &[0.25][..])
    );
}
