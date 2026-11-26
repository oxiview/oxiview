use super::*;
use crate::{
    FrameDemand, FrameKind, FrameTiming, ReducedMotionPolicy,
    window_runtime::{WindowRuntime, with_frame_timing},
};
use oxiview_platform::{Error, SystemPreferences, WindowWake, WindowWaker};
use oxiview_style::Display;
use std::sync::Arc;

fn indicator(tree: &mut UiTree, parent: NodeId) -> NodeId {
    let mut style = absolute(0.0, 0.0, 14.0, 14.0);
    style.hit_test = false;
    tree.append(parent, style).unwrap()
}

fn red_mark(tree: &mut UiTree, parent: NodeId) {
    let mut mark = absolute(9.0, 6.0, 3.0, 2.0);
    mark.hit_test = false;
    mark.background = red();
    tree.append(parent, mark).unwrap();
}

fn near(actual: Point, expected: Point) {
    assert!(
        (actual.x() - expected.x()).abs() < 1e-10 && (actual.y() - expected.y()).abs() < 1e-10,
        "{actual:?} != {expected:?}",
    );
}

#[test]
fn predicted_rotation_of_mounted_decoration_wraps_without_layout_or_repainting_content() {
    let mut tree = UiTree::new().unwrap();
    let root = tree.root();
    let parent = tree.append(root, absolute(17.0, 31.0, 40.0, 40.0)).unwrap();
    let mut sibling = absolute(90.0, 0.0, 20.0, 20.0);
    sibling.background = blue();
    let sibling = tree.append(root, sibling).unwrap();
    let initial = tree.paint(VIEWPORT, 1.0).unwrap();
    tree.advance_style_transitions(Duration::from_secs(1))
        .unwrap();

    let spin = indicator(&mut tree, parent);
    red_mark(&mut tree, spin);
    let center = Point::new(7.0, 7.0);
    let period = Duration::from_nanos(8);
    assert!(tree.set_repeating_rotation(spin, center, period).unwrap());
    assert!(tree.frame_demand().style_animation);

    let first = Duration::from_secs(1_209_600) + Duration::from_nanos(3);
    assert!(!tree.advance_style_transitions(first).unwrap());
    let still = tree.paint(VIEWPORT, 1.0).unwrap();
    assert_eq!(color_draws(&still)[0].1, Affine::IDENTITY);
    let diag = tree.diagnostics();
    let spin_group = group(&tree, spin);
    let sibling_group = group(&tree, sibling);
    let origin = tree.bounds(spin).unwrap().origin();
    let pivot = Point::new(origin.x() + center.x(), origin.y() + center.y());
    let mark = Point::new(pivot.x() + 3.0, pivot.y());
    let later = first + Duration::from_secs(604_800);

    for (ns, x, y) in [(2, 0.0, 3.0), (4, -3.0, 0.0), (6, 0.0, -3.0), (8, 3.0, 0.0)] {
        let at = later + Duration::from_nanos(ns);
        tree.dispatch(
            &WindowEvent::Frame {
                predicted_presentation_timestamp: at,
                refresh_interval: Duration::from_millis(16),
            },
            VIEWPORT,
            |_, _, _| {},
        )
        .unwrap();
        let scene = tree.paint(VIEWPORT, 1.0).unwrap();
        let draws = color_draws(&scene);
        let (color, transform, _, _) = draws[0];
        assert_eq!(color, red());
        near(transform.transform_point(pivot), pivot);
        near(
            transform.transform_point(mark),
            Point::new(pivot.x() + x, pivot.y() + y),
        );
        if ns == 8 {
            assert_eq!(transform, Affine::IDENTITY);
            assert_eq!(scene.scene, still.scene);
        }
        assert!(std::ptr::eq(
            still.scene.content(sibling_group).unwrap(),
            scene.scene.content(sibling_group).unwrap(),
        ));
        assert_eq!(group(&tree, spin), spin_group);
        assert!(!tree.advance_style_transitions(at).unwrap());
        assert!(
            !tree
                .advance_style_transitions(at - Duration::from_nanos(1))
                .unwrap()
        );
        assert!(!tree.set_repeating_rotation(spin, center, period).unwrap());
        assert!(!tree.frame_demand().needs_paint);
    }
    assert_eq!(color_draws(&initial).len(), 1);
    assert_eq!(tree.bounds(spin).unwrap().origin(), origin);
    assert_eq!(
        tree.diagnostics(),
        crate::UiDiagnostics {
            scene_updates: diag.scene_updates + 4,
            ..diag
        }
    );
}

#[test]
fn repeating_rotation_composes_with_style_transition_and_explicit_override() {
    let mut tree = UiTree::new().unwrap();
    let root = tree.root();
    let spin = indicator(&mut tree, root);
    red_mark(&mut tree, spin);
    let mut style = tree.style(spin).unwrap().clone();
    style.transform = scale(2.0).then(shift(5.0, 0.0));
    style.opacity = 0.75;
    tree.set_style(spin, style.clone()).unwrap();
    tree.paint(VIEWPORT, 1.0).unwrap();
    tree.set_repeating_rotation(spin, Point::new(7.0, 7.0), Duration::from_millis(400))
        .unwrap();
    tree.advance_style_transitions(Duration::ZERO).unwrap();
    tree.advance_style_transitions(Duration::from_millis(100))
        .unwrap();

    let mark = Point::new(10.0, 7.0);
    let assert_paint = |tree: &mut UiTree, position, opacity| {
        let draws = color_draws(&tree.paint(VIEWPORT, 1.0).unwrap());
        near(draws[0].1.transform_point(mark), position);
        assert_eq!(draws[0].3, [opacity]);
    };
    assert_paint(&mut tree, Point::new(19.0, 20.0), 0.75);

    style.transform = scale(3.0);
    style.opacity = 0.5;
    assert!(tree.set_style(spin, style.clone()).unwrap());
    assert_paint(&mut tree, Point::new(21.0, 30.0), 0.5);

    tree.set_composite(spin, shift(10.0, 20.0), 0.875).unwrap();
    assert_paint(&mut tree, Point::new(17.0, 30.0), 0.875);
    style.transform = scale(5.0);
    style.opacity = 0.25;
    tree.transition_style(
        spin,
        style.clone(),
        MotionSpec::Timed {
            duration: Duration::from_millis(200),
            easing: Easing::Linear,
        },
    )
    .unwrap();
    tree.advance_style_transitions(Duration::from_millis(200))
        .unwrap();
    tree.advance_style_transitions(Duration::from_millis(300))
        .unwrap();
    assert_paint(&mut tree, Point::new(17.0, 24.0), 0.875);
    tree.clear_composite(spin).unwrap();
    assert_paint(&mut tree, Point::new(28.0, 16.0), 0.375);
    assert_eq!(tree.style(spin).unwrap(), &style);

    assert!(tree.clear_repeating_rotation(spin).unwrap());
    assert!(!tree.clear_repeating_rotation(spin).unwrap());
    assert_paint(&mut tree, Point::new(40.0, 28.0), 0.375);
    assert!(tree.frame_demand().style_animation);
    tree.advance_style_transitions(Duration::from_millis(400))
        .unwrap();
    assert_paint(&mut tree, Point::new(50.0, 35.0), 0.25);
    assert_eq!(tree.frame_demand(), FrameDemand::default());
}

#[test]
fn nested_suppression_and_reparenting_update_rotation_demand_immediately() {
    let mut tree = UiTree::new().unwrap();
    let root = tree.root();
    let parent_style = absolute(0.0, 0.0, 50.0, 50.0);
    let outer = tree.append(root, parent_style.clone()).unwrap();
    let inner = tree.append(outer, parent_style.clone()).unwrap();
    let spin = indicator(&mut tree, inner);
    red_mark(&mut tree, spin);
    let mut display_none = parent_style.clone();
    display_none.layout.display = Display::None;
    tree.set_style(outer, display_none.clone()).unwrap();
    let center = Point::new(7.0, 7.0);
    let period = Duration::from_millis(400);
    assert!(tree.set_repeating_rotation(spin, center, period).unwrap());
    assert!(!tree.frame_demand().style_animation);
    assert!(color_draws(&tree.paint(VIEWPORT, 1.0).unwrap()).is_empty());

    tree.set_visible(inner, false).unwrap();
    tree.set_style(outer, parent_style.clone()).unwrap();
    assert!(!tree.frame_demand().style_animation);
    tree.set_visible(inner, true).unwrap();
    assert!(tree.frame_demand().style_animation);
    assert_eq!(color_draws(&tree.paint(VIEWPORT, 1.0).unwrap()).len(), 1);

    tree.set_style(outer, display_none.clone()).unwrap();
    assert!(!tree.frame_demand().style_animation);
    tree.set_style(outer, parent_style).unwrap();
    assert!(tree.frame_demand().style_animation);
    let hidden_parent = tree.append(root, display_none).unwrap();
    tree.reparent(inner, hidden_parent, 0).unwrap();
    assert!(!tree.frame_demand().style_animation);
    assert!(color_draws(&tree.paint(VIEWPORT, 1.0).unwrap()).is_empty());
    tree.reparent(inner, outer, 0).unwrap();
    assert!(tree.frame_demand().style_animation);
    tree.set_visible(outer, false).unwrap();
    assert!(!tree.frame_demand().style_animation);
    tree.set_visible(outer, true).unwrap();
    assert!(tree.frame_demand().style_animation);
    tree.remove(outer).unwrap();
    assert!(!tree.frame_demand().style_animation);
    assert_eq!(tree.clear_repeating_rotation(spin), Err(UiError::StaleNode));
    assert!(color_draws(&tree.paint(VIEWPORT, 1.0).unwrap()).is_empty());
    assert_eq!(tree.frame_demand(), FrameDemand::default());
}

#[test]
fn reduced_motion_and_window_visibility_control_the_registered_frame_clock() {
    struct Waker;
    impl WindowWake for Waker {
        fn wake(&self) -> Result<(), Error> {
            Ok(())
        }
    }

    let runtime = WindowRuntime::new(WindowWaker::new(Arc::new(Waker))).unwrap();
    runtime
        .enter(|| {
            let mut tree = UiTree::new()?;
            tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)?;
            let root = tree.root();
            let spin = indicator(&mut tree, root);
            red_mark(&mut tree, spin);
            let center = Point::new(7.0, 7.0);
            let period = Duration::from_millis(400);
            tree.set_repeating_rotation(spin, center, period)?;

            let paint = |tree: &mut UiTree, millis| {
                with_frame_timing(
                    FrameTiming {
                        predicted_presentation_timestamp: Duration::from_millis(millis),
                        refresh_interval: Duration::from_millis(16),
                        kind: FrameKind::Vsync,
                    },
                    || color_draws(&tree.paint(VIEWPORT, 1.0).unwrap())[0].1,
                )
            };
            let visibility = |tree: &mut UiTree, visible, millis| {
                tree.dispatch(
                    &WindowEvent::VisibilityChanged {
                        visible,
                        timestamp: Duration::from_millis(millis),
                    },
                    VIEWPORT,
                    |_, _, _| {},
                )
            };
            assert_eq!(paint(&mut tree, 0), Affine::IDENTITY);
            assert_eq!(paint(&mut tree, 100), Affine::IDENTITY);
            assert_eq!(runtime.frame_demand(), FrameDemand::default());
            tree.set_reduced_motion_policy(ReducedMotionPolicy::System)?;
            assert!(runtime.frame_demand().style_animation);
            assert_eq!(paint(&mut tree, 1_003), Affine::IDENTITY);
            assert_ne!(paint(&mut tree, 1_103), Affine::IDENTITY);

            visibility(&mut tree, false, 1_104)?;
            assert!(!runtime.frame_demand().style_animation);
            assert_eq!(paint(&mut tree, 1_303), Affine::IDENTITY);
            assert_eq!(runtime.frame_demand(), FrameDemand::default());
            visibility(&mut tree, true, 1_304)?;
            assert!(runtime.frame_demand().style_animation);
            assert_eq!(paint(&mut tree, 1_503), Affine::IDENTITY);
            assert_ne!(paint(&mut tree, 1_603), Affine::IDENTITY);

            tree.dispatch(
                &WindowEvent::PreferencesChanged {
                    preferences: SystemPreferences {
                        reduced_motion: Some(true),
                        ..Default::default()
                    },
                },
                VIEWPORT,
                |_, _, _| {},
            )?;
            assert!(!runtime.frame_demand().style_animation);
            assert_eq!(paint(&mut tree, 1_703), Affine::IDENTITY);
            tree.set_system_preferences(SystemPreferences::default())?;
            assert!(runtime.frame_demand().style_animation);
            assert_eq!(paint(&mut tree, 1_703), Affine::IDENTITY);
            assert_ne!(paint(&mut tree, 1_803), Affine::IDENTITY);
            assert!(tree.clear_repeating_rotation(spin)?);
            assert!(!runtime.frame_demand().style_animation);
            assert_eq!(paint(&mut tree, 2_003), Affine::IDENTITY);
            assert_eq!(runtime.frame_demand(), FrameDemand::default());
            tree.set_repeating_rotation(spin, center, period)?;
            assert!(runtime.frame_demand().style_animation);
            tree.dispatch(&WindowEvent::Destroyed, VIEWPORT, |_, _, _| {})?;
            assert_eq!(runtime.frame_demand(), FrameDemand::default());
            assert_eq!(tree.frame_demand(), FrameDemand::default());
            assert_eq!(tree.clear_repeating_rotation(spin), Err(UiError::Closed));
            Ok(())
        })
        .unwrap();
}

#[test]
fn repeating_rotation_rejects_invalid_parameters_before_changing_registration() {
    let mut tree = UiTree::new().unwrap();
    let root = tree.root();
    let center = Point::new(0.0, 0.0);
    let period = Duration::from_millis(400);
    for (center, period) in [
        (Point::new(f64::NAN, 0.0), period),
        (Point::new(0.0, f64::INFINITY), period),
        (center, Duration::ZERO),
    ] {
        assert!(matches!(
            tree.set_repeating_rotation(root, center, period),
            Err(UiError::Style(_))
        ));
    }
    assert!(!tree.frame_demand().style_animation);
    assert!(tree.set_repeating_rotation(root, center, period).unwrap());
    assert!(
        tree.set_repeating_rotation(root, center, Duration::ZERO)
            .is_err()
    );
    assert!(!tree.set_repeating_rotation(root, center, period).unwrap());
}
