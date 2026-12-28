//! Hermetic tests for Stage 3 retained UI extensions: gradient borders, alpha masks,
//! zero-copy subtree references, on-demand animation drivers, and delayed-exit presence.

use oxiview_base::{Affine, Color, CornerRadii, Point, Size};
use oxiview_core::{
    AnimationStatus, NodeId, PresenceSpec, ReducedMotionPolicy, UiError, UiTree, node,
    presence_show,
};
use oxiview_reactive::{Scope, signal};
use oxiview_scene::{Brush, NodeId as SceneNodeId, NodeKind, Primitive, Scene};
use oxiview_style::{
    BackgroundGradient, Display, Edges, GradientStop, Length, LinearGradient, Overflow, Style,
    motion::{Easing, MotionSpec},
};
use std::{cell::Cell, rc::Rc, time::Duration};

fn collect_nodes(scene: &Scene, root: SceneNodeId, out: &mut Vec<NodeKind>) {
    if let Ok(kind) = scene.content(root) {
        out.push(kind.clone());
    }
    if let Ok(children) = scene.children(Some(root)) {
        for &child in children {
            collect_nodes(scene, child, out);
        }
    }
}

fn stop(position: f64, color: Color) -> GradientStop {
    GradientStop { position, color }
}

fn horizontal_fade_mask() -> BackgroundGradient {
    LinearGradient {
        angle_deg: 90.0,
        stops: vec![
            stop(0.0, Color::from_rgba8(255, 255, 255, 255)),
            stop(1.0, Color::from_rgba8(255, 255, 255, 0)),
        ],
    }
}

fn radial_border_gradient(start_color: Color, end_color: Color) -> BackgroundGradient {
    BackgroundGradient::Radial {
        start_center: Point::new(10.0, 10.0),
        start_radius: 0.0,
        end_center: Point::new(50.0, 50.0),
        end_radius: 60.0,
        stops: vec![stop(0.0, start_color), stop(1.0, end_color)],
    }
}

#[test]
fn border_gradient_paints_and_updates_incrementally() {
    let mut tree = UiTree::new().unwrap();
    let mut style = Style::default();
    style.layout.width = Length::Points(80.0);
    style.layout.height = Length::Points(80.0);
    style.layout.border_width = Edges::all(4.0);
    style.border_radii = CornerRadii::uniform(12.0);
    style.border_color = Color::from_rgba8(0, 0, 0, 0);
    style.border_gradient = Some(radial_border_gradient(
        Color::from_rgba8(255, 255, 255, 255),
        Color::from_rgba8(40, 80, 200, 255),
    ));

    let card = tree.append(tree.root(), style.clone()).unwrap();
    let viewport = Size::new(120.0, 120.0);
    let painted = tree.paint(viewport, 1.0).unwrap();

    let mut kinds = Vec::new();
    collect_nodes(&painted.scene, painted.root, &mut kinds);
    let has_radial_stroke = kinds.iter().any(|kind| {
        matches!(
            kind,
            NodeKind::Draw(Primitive::Stroke(_, _, width, Brush::RadialGradient { .. }))
            if (*width - 4.0).abs() < 1e-6
        )
    });
    assert!(has_radial_stroke, "expected radial gradient border stroke");

    let builds_before = tree.diagnostics().scene_builds;
    style.border_gradient = Some(LinearGradient {
        angle_deg: 45.0,
        stops: vec![
            stop(0.0, Color::from_rgba8(255, 0, 0, 255)),
            stop(1.0, Color::from_rgba8(0, 255, 0, 255)),
        ],
    });
    assert!(tree.set_style(card, style.clone()).unwrap());
    let updated = tree.paint(viewport, 1.0).unwrap();
    assert_eq!(
        tree.diagnostics().scene_builds,
        builds_before,
        "border_gradient edit should update incrementally without scene rebuild"
    );

    let mut updated_kinds = Vec::new();
    collect_nodes(&updated.scene, updated.root, &mut updated_kinds);
    assert!(updated_kinds.iter().any(|kind| {
        matches!(
            kind,
            NodeKind::Draw(Primitive::Stroke(_, _, _, Brush::LinearGradient(_, _, _)))
        )
    }));

    style.border_gradient = None;
    style.border_color = Color::from_rgba8(20, 30, 40, 255);
    assert!(tree.set_style(card, style).unwrap());
    let fallback = tree.paint(viewport, 1.0).unwrap();
    let mut fallback_kinds = Vec::new();
    collect_nodes(&fallback.scene, fallback.root, &mut fallback_kinds);
    assert!(fallback_kinds.iter().any(|kind| {
        matches!(
            kind,
            NodeKind::Draw(Primitive::Stroke(_, _, _, Brush::Solid(c)))
            if *c == Color::from_rgba8(20, 30, 40, 255)
        )
    }));
}

#[test]
fn alpha_mask_fades_node_subtree_smoothly() {
    let mut tree = UiTree::new().unwrap();
    let mut style = Style::default();
    style.layout.width = Length::Points(100.0);
    style.layout.height = Length::Points(40.0);
    style.border_radii = CornerRadii::uniform(8.0);
    style.background = Color::from_rgba8(255, 80, 40, 255);

    let masked = tree
        .mount(
            tree.root(),
            node().style(style).alpha_mask(horizontal_fade_mask()),
        )
        .unwrap();
    let painted = tree.paint(Size::new(200.0, 100.0), 1.0).unwrap();

    let mut kinds = Vec::new();
    collect_nodes(&painted.scene, painted.root, &mut kinds);
    let mask_found = kinds.iter().any(|kind| {
        matches!(
            kind,
            NodeKind::AlphaMask {
                rect,
                radii,
                brush: Brush::LinearGradient(_, _, stops),
            } if rect.size() == Size::new(100.0, 40.0)
                && *radii == CornerRadii::uniform(8.0)
                && stops.len() == 2
        )
    });
    assert!(
        mask_found,
        "expected NodeKind::AlphaMask matching node border box"
    );

    // Clearing the mask removes NodeKind::AlphaMask from the painted scene.
    assert!(tree.set_alpha_mask(masked, None).unwrap());
    assert_eq!(tree.alpha_mask(masked).unwrap(), None);
    let unmasked = tree.paint(Size::new(200.0, 100.0), 1.0).unwrap();
    let mut unmasked_kinds = Vec::new();
    collect_nodes(&unmasked.scene, unmasked.root, &mut unmasked_kinds);
    assert!(
        !unmasked_kinds
            .iter()
            .any(|kind| matches!(kind, NodeKind::AlphaMask { .. }))
    );

    // Invalid gradient is rejected.
    let invalid = LinearGradient {
        angle_deg: f64::INFINITY,
        stops: vec![
            stop(0.0, Color::from_rgba8(255, 255, 255, 255)),
            stop(1.0, Color::from_rgba8(255, 255, 255, 0)),
        ],
    };
    assert!(matches!(
        tree.set_alpha_mask(masked, Some(invalid)),
        Err(UiError::Style(_))
    ));
}

#[test]
fn subtree_reference_magnifies_target_and_rejects_cycles() {
    let mut tree = UiTree::new().unwrap();
    let mut loupe_style = Style::default();
    loupe_style.layout.width = Length::Points(64.0);
    loupe_style.layout.height = Length::Points(64.0);
    loupe_style.overflow = Overflow::Clip;
    loupe_style.border_radii = CornerRadii::uniform(32.0);

    let mut stage_style = Style::default();
    stage_style.layout.width = Length::Points(120.0);
    stage_style.layout.height = Length::Points(80.0);
    stage_style.background = Color::from_rgba8(40, 120, 220, 255);

    // Mount loupe BEFORE stage to verify post-mount resolution handles later siblings.
    let loupe = tree.append(tree.root(), loupe_style).unwrap();
    let stage = tree.append(tree.root(), stage_style).unwrap();
    let stage_child = tree.append(stage, Style::default()).unwrap();

    // Reject self-reference, ancestor/descendant, nonfinite transform, and transitive cycles.
    assert_eq!(
        tree.set_subtree_reference(loupe, Some((loupe, Affine::IDENTITY))),
        Err(UiError::Cycle)
    );
    assert_eq!(
        tree.set_subtree_reference(stage, Some((stage_child, Affine::IDENTITY))),
        Err(UiError::Cycle)
    );
    assert_eq!(
        tree.set_subtree_reference(stage_child, Some((stage, Affine::IDENTITY))),
        Err(UiError::Cycle)
    );
    assert!(matches!(
        tree.set_subtree_reference(
            loupe,
            Some((stage, Affine::new([f64::NAN, 0.0, 0.0, 1.0, 0.0, 0.0]))),
        ),
        Err(UiError::Style(_))
    ));

    let magnify = Affine::new([2.0, 0.0, 0.0, 2.0, -20.0, -10.0]);
    assert!(
        tree.set_subtree_reference(loupe, Some((stage, magnify)))
            .unwrap()
    );

    // Transitive cycle: stage -> loupe would now form loupe -> stage -> loupe.
    assert_eq!(
        tree.set_subtree_reference(stage, Some((loupe, Affine::IDENTITY))),
        Err(UiError::Cycle)
    );

    let viewport = Size::new(240.0, 160.0);
    let painted = tree.paint(viewport, 1.0).unwrap();
    let mut kinds = Vec::new();
    collect_nodes(&painted.scene, painted.root, &mut kinds);
    assert!(
        kinds
            .iter()
            .any(|kind| { matches!(kind, NodeKind::Reference(_, tf) if *tf == magnify) })
    );

    // Updating only the affine reuses the paint cache without rebuilding.
    let builds_before = tree.diagnostics().scene_builds;
    let panned = Affine::new([2.0, 0.0, 0.0, 2.0, -30.0, -15.0]);
    assert!(
        tree.set_subtree_reference(loupe, Some((stage, panned)))
            .unwrap()
    );
    let updated = tree.paint(viewport, 1.0).unwrap();
    assert_eq!(tree.diagnostics().scene_builds, builds_before);
    let mut updated_kinds = Vec::new();
    collect_nodes(&updated.scene, updated.root, &mut updated_kinds);
    assert!(
        updated_kinds
            .iter()
            .any(|kind| { matches!(kind, NodeKind::Reference(_, tf) if *tf == panned) })
    );

    // Removing the target cleans up the reference so subsequent paint succeeds cleanly.
    tree.remove(stage).unwrap();
    assert_eq!(tree.subtree_reference(loupe).unwrap(), None);
    let after_remove = tree.paint(viewport, 1.0).unwrap();
    let mut after_kinds = Vec::new();
    collect_nodes(&after_remove.scene, after_remove.root, &mut after_kinds);
    assert!(
        !after_kinds
            .iter()
            .any(|kind| matches!(kind, NodeKind::Reference(_, _)))
    );
}

#[test]
fn animation_driver_requests_frames_while_active_and_settles_to_zero_fps() {
    let mut tree = UiTree::new().unwrap();
    let ticks = Rc::new(Cell::new(0u32));
    let ticks_cb = Rc::clone(&ticks);

    let target = tree
        .mount(
            tree.root(),
            node().on_animation_frame(move |tree, id, _at| {
                let count = ticks_cb.get() + 1;
                ticks_cb.set(count);
                let mut style = tree.style(id)?.clone();
                style.opacity = f64::from(count).min(3.0) / 3.0;
                tree.set_style(id, style)?;
                if count >= 3 {
                    Ok(AnimationStatus::Settled)
                } else {
                    Ok(AnimationStatus::Active)
                }
            }),
        )
        .unwrap();

    assert!(tree.frame_demand().style_animation);

    tree.advance_style_transitions(Duration::from_millis(16))
        .unwrap();
    assert_eq!(ticks.get(), 1);
    assert!(tree.frame_demand().style_animation);

    tree.advance_style_transitions(Duration::from_millis(32))
        .unwrap();
    assert_eq!(ticks.get(), 2);
    assert!(tree.frame_demand().style_animation);

    tree.advance_style_transitions(Duration::from_millis(48))
        .unwrap();
    assert_eq!(ticks.get(), 3);
    assert!(
        !tree.frame_demand().style_animation,
        "settled driver must drop style_animation demand to 0.0 FPS"
    );

    // Subsequent ticks do not invoke settled driver.
    tree.advance_style_transitions(Duration::from_millis(64))
        .unwrap();
    assert_eq!(ticks.get(), 3);

    // Waking the driver resumes frame demand and ticks.
    tree.wake_animation_driver(target).unwrap();
    assert!(tree.frame_demand().style_animation);
    tree.advance_style_transitions(Duration::from_millis(80))
        .unwrap();
    assert_eq!(ticks.get(), 4);
    assert!(!tree.frame_demand().style_animation);

    // Re-wake, then unmount -> demand must drop cleanly to false.
    tree.wake_animation_driver(target).unwrap();
    assert!(tree.frame_demand().style_animation);
    tree.remove(target).unwrap();
    assert!(!tree.frame_demand().style_animation);
}

#[test]
fn presence_holds_exiting_child_until_settled_and_unmounts_immediately_under_reduce_motion() {
    let scope = Scope::new().unwrap();
    let visible = scope.owner().run(|| signal(true)).unwrap();
    let mounted_id = Rc::new(Cell::new(None::<NodeId>));
    let mounted_cb = Rc::clone(&mounted_id);

    let spec = PresenceSpec::new(
        MotionSpec::Timed {
            duration: Duration::from_millis(100),
            easing: Easing::EaseOut,
        },
        MotionSpec::Timed {
            duration: Duration::from_millis(120),
            easing: Easing::EaseIn,
        },
    )
    .with_hidden_opacity(0.0)
    .with_hidden_scale(0.95)
    .with_hidden_blur(2.0);

    let mut tree = UiTree::new().unwrap();
    let viewport = Size::new(200.0, 200.0);
    let container = tree
        .mount(
            tree.root(),
            presence_show(visible, spec, move || {
                let mut child_style = Style::default();
                child_style.layout.display = Display::Block;
                child_style.layout.width = Length::Points(50.0);
                child_style.layout.height = Length::Points(50.0);
                let mounted_cb = Rc::clone(&mounted_cb);
                Ok(node()
                    .style(child_style)
                    .on_mount(move |id| mounted_cb.set(Some(id))))
            }),
        )
        .unwrap();

    let first_child = mounted_id.get().expect("child mounted when visible");
    assert!(tree.contains(first_child));
    tree.advance_style_transitions(Duration::from_millis(0))
        .unwrap();
    tree.advance_style_transitions(Duration::from_millis(150))
        .unwrap();
    assert!(!tree.frame_demand().style_animation);

    // Transition true -> false: child stays mounted during exit, wrapper has hit_test = false.
    visible.set(false).unwrap();
    tree.flush_updates(viewport, |_, _, _| {}).unwrap();
    assert!(tree.contains(first_child));
    assert!(!tree.style(container).unwrap().hit_test);
    assert!(tree.frame_demand().style_animation);

    // Mid-exit flip false -> true cancels unmount and preserves the same child NodeId.
    tree.advance_style_transitions(Duration::from_millis(200))
        .unwrap();
    assert!(tree.contains(first_child));
    visible.set(true).unwrap();
    tree.flush_updates(viewport, |_, _, _| {}).unwrap();
    assert!(tree.contains(first_child));
    assert_eq!(mounted_id.get(), Some(first_child));
    tree.advance_style_transitions(Duration::from_millis(350))
        .unwrap();
    assert!(tree.contains(first_child));
    assert!(!tree.frame_demand().style_animation);

    // Transition true -> false again and let exit settle completely.
    visible.set(false).unwrap();
    tree.flush_updates(viewport, |_, _, _| {}).unwrap();
    assert!(tree.contains(first_child));
    tree.advance_style_transitions(Duration::from_millis(400))
        .unwrap();
    assert!(tree.contains(first_child));
    tree.advance_style_transitions(Duration::from_millis(600))
        .unwrap();
    assert!(
        !tree.contains(first_child),
        "child should unmount once exit transition settles"
    );
    assert!(!tree.frame_demand().style_animation);

    // Under ReducedMotionPolicy::Always, hiding unmounts immediately (0ms).
    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)
        .unwrap();
    visible.set(true).unwrap();
    tree.flush_updates(viewport, |_, _, _| {}).unwrap();
    let second_child = mounted_id.get().expect("second child mounted");
    assert_ne!(second_child, first_child);
    assert!(tree.contains(second_child));

    visible.set(false).unwrap();
    tree.flush_updates(viewport, |_, _, _| {}).unwrap();
    assert!(
        !tree.contains(second_child),
        "reduce motion must unmount immediately without delay"
    );
    assert!(!tree.frame_demand().style_animation);
}

#[test]
fn reparent_with_direct_or_transitive_subtree_reference_rejects_cycles_atomically()
-> Result<(), UiError> {
    let mut tree = UiTree::new()?;
    let root = tree.root();
    let a = tree.append(root, Style::default())?;
    let b = tree.append(root, Style::default())?;
    let c = tree.append(root, Style::default())?;
    let nested = tree.append(c, Style::default())?;
    let reference = Some((b, Affine::IDENTITY));
    tree.set_subtree_reference(a, reference)?;
    tree.set_subtree_reference(b, Some((c, Affine::IDENTITY)))?;
    for (child, parent) in [(a, b), (a, nested), (b, a)] {
        assert_eq!(tree.reparent(child, parent, 0), Err(UiError::Cycle));
        assert_eq!(tree.children(root)?, &[a, b, c]);
        assert_eq!(tree.parent(a)?, Some(root));
        assert_eq!(tree.subtree_reference(a)?, reference);
        tree.paint(Size::new(200.0, 100.0), 1.0)?;
    }
    tree.set_subtree_reference(a, None)?;
    tree.reparent(a, nested, 0)?;
    assert_eq!(tree.parent(a)?, Some(nested));
    Ok(())
}

#[test]
fn layout_observer_resize_commits_child_geometry_and_skips_unchanged_frames() -> Result<(), UiError>
{
    let mut tree = UiTree::new()?;
    tree.layout(Size::new(160.0, 80.0))?;
    let notifications = Rc::new(Cell::new(0));
    let count = Rc::clone(&notifications);
    let mut fill = Style::default();
    fill.layout.width = Length::Percent(1.0);
    let parent = tree.mount(
        tree.root(),
        node()
            .style(fill)
            .child(node())
            .on_layout_change(move |tree, id, bounds| {
                assert_eq!(bounds, tree.layout_bounds(id)?);
                count.set(count.get() + 1);
                let child = tree.children(id)?[0];
                let mut style = tree.style(child)?.clone();
                style.layout.width = Length::Points(bounds.size().width() / 2.0);
                tree.set_style(child, style)?;
                Ok(())
            }),
    )?;
    let child = tree.children(parent)?[0];
    assert_eq!(tree.bounds(child)?.size().width(), 80.0);
    assert_eq!(notifications.get(), 1);
    let viewport = Size::new(240.0, 80.0);
    tree.paint(viewport, 1.0)?;
    assert_eq!(tree.bounds(child)?.size().width(), 120.0);
    tree.paint(viewport, 1.0)?;
    assert_eq!(notifications.get(), 2);
    assert!(!tree.frame_demand().needs_frame());
    tree.set_visible(parent, false)?;
    tree.layout(viewport)?;
    tree.set_visible(parent, true)?;
    tree.layout(viewport)?;
    assert_eq!(notifications.get(), 3);
    tree.remove(parent)?;
    tree.mount(tree.root(), node())?;
    tree.layout(Size::new(300.0, 80.0))?;
    assert_eq!(notifications.get(), 3);
    Ok(())
}

#[test]
fn layout_observer_unstable_feedback_fails_with_a_bounded_error() -> Result<(), UiError> {
    let mut tree = UiTree::new()?;
    tree.layout(Size::new(120.0, 80.0))?;
    let result = tree.mount(
        tree.root(),
        node().on_layout_change(|tree, id, rect| {
            let mut style = tree.style(id)?.clone();
            style.layout.width = Length::Points(if rect.size().width() == 32.0 {
                48.0
            } else {
                32.0
            });
            tree.set_style(id, style)?;
            Ok(())
        }),
    );
    assert_eq!(result, Err(UiError::BudgetExceeded));
    assert!(tree.children(tree.root())?.is_empty());
    Ok(())
}
