//! Window-space geometry, handoff, and scheduler contracts for compositor layout motion.

use oxiview_base::{Affine, Color, Point, Rect, Size};
use oxiview_core::{ReducedMotionPolicy, UiTree, node, show};
use oxiview_reactive::{Scope, signal};
use oxiview_scene::{Brush, EncodedNode, Primitive};
use oxiview_style::{
    Display, LayoutStyle, Length, Position, Style,
    motion::{Easing, MotionSpec, Spring},
};
use std::time::Duration;

const VIEWPORT: Size = Size::new(480.0, 160.0);
const TIMED: MotionSpec = MotionSpec::Timed {
    duration: Duration::from_millis(100),
    easing: Easing::Linear,
};
type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn window_tree() -> TestResult<UiTree> {
    let mut tree = UiTree::new()?;
    tree.layout(VIEWPORT)?;
    Ok(tree)
}

fn sized(width: f64, height: f64) -> Style {
    Style {
        layout: LayoutStyle {
            width: Length::Points(width),
            height: Length::Points(height),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn marker_color() -> Color {
    Color::from_rgba8(50, 100, 180, 255)
}

fn marker(width: f64, height: f64) -> Style {
    Style {
        background: marker_color(),
        ..sized(width, height)
    }
}

fn painted_marker(tree: &mut UiTree) -> TestResult<Rect> {
    let painted = tree.paint(VIEWPORT, 1.0)?;
    for draw in painted.scene.encode(painted.root)?.nodes {
        if let EncodedNode::Draw {
            transform,
            primitive: Primitive::Fill(rect, _, Brush::Solid(color)),
            ..
        } = draw
            && color == marker_color()
        {
            let [x0, y0, x1, y1] = rect.edges();
            let first = transform.transform_point(Point::new(x0, y0));
            let last = transform.transform_point(Point::new(x1, y1));
            return Ok(Rect::new(first.x(), first.y(), last.x(), last.y()));
        }
    }
    Err("missing painted marker".into())
}

fn tick(tree: &mut UiTree, millis: u64) -> TestResult {
    tree.advance_style_transitions(Duration::from_millis(millis))?;
    Ok(())
}

#[test]
fn sibling_insertion_and_resize_animate_in_the_compositor_without_relayout() -> TestResult {
    let mut tree = window_tree()?;
    let row = tree.root();
    let item = tree.mount(row, node().style(marker(30.0, 8.0)).animate_layout(TIMED))?;
    let first = Rect::new(0.0, 0.0, 30.0, 8.0);
    assert_eq!(painted_marker(&mut tree)?, first);
    assert!(!tree.frame_demand().style_animation);

    tree.insert(row, 0, sized(120.0, 20.0))?;
    tree.set_style(item, marker(60.0, 20.0))?;
    let last = Rect::new(120.0, 0.0, 180.0, 20.0);
    assert_eq!(painted_marker(&mut tree)?, first);
    assert_eq!(tree.layout_bounds(item)?, last);
    assert!(tree.frame_demand().style_animation);
    let layouts = tree.diagnostics().layout_passes;
    tick(&mut tree, 0)?;
    tick(&mut tree, 50)?;
    assert_eq!(
        painted_marker(&mut tree)?,
        Rect::new(60.0, 0.0, 105.0, 14.0)
    );
    assert_eq!(tree.hit_test(Point::new(80.0, 6.0))?, Some(item));
    assert!(tree.frame_demand().style_animation);

    tick(&mut tree, 100)?;
    assert!(tree.frame_demand().needs_paint);
    assert_eq!(painted_marker(&mut tree)?, last);
    assert!(!tree.frame_demand().style_animation);
    assert_eq!(tree.diagnostics().layout_passes, layouts);
    Ok(())
}

#[test]
fn nested_layout_transitions_compensate_for_the_parents_scale_and_motion() -> TestResult {
    let mut tree = window_tree()?;
    let root = tree.root();
    let parent_style = Style {
        transform: Affine::new([2.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
        ..sized(100.0, 30.0)
    };
    let parent = tree.mount(root, node().style(parent_style).animate_layout(TIMED))?;
    tree.mount(
        parent,
        node().style(marker(20.0, 8.0)).animate_layout(TIMED),
    )?;
    let first = Rect::new(0.0, 0.0, 40.0, 8.0);
    assert_eq!(painted_marker(&mut tree)?, first);
    tree.insert(root, 0, sized(120.0, 30.0))?;
    tree.insert(parent, 0, sized(20.0, 8.0))?;
    assert_eq!(painted_marker(&mut tree)?, first);
    tick(&mut tree, 0)?;
    tick(&mut tree, 50)?;
    assert_eq!(painted_marker(&mut tree)?, Rect::new(80.0, 0.0, 120.0, 8.0));
    tick(&mut tree, 100)?;
    assert_eq!(
        painted_marker(&mut tree)?,
        Rect::new(160.0, 0.0, 200.0, 8.0)
    );
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn reparent_between_coincident_layout_boxes_animates_the_new_window_position() -> TestResult {
    for move_wrapper in [false, true] {
        let mut tree = window_tree()?;
        let root = tree.root();
        let mut parent_style = sized(100.0, 30.0);
        parent_style.layout.position = Position::Absolute;
        parent_style.layout.inset.left = Length::Points(0.0);
        parent_style.layout.inset.top = Length::Points(0.0);
        let left = tree.append(root, parent_style.clone())?;
        parent_style.transform = Affine::new([1.0, 0.0, 0.0, 1.0, 120.0, 0.0]);
        let right = tree.append(root, parent_style)?;
        let wrapper = tree.append(left, sized(80.0, 20.0))?;
        let item = tree.mount(
            wrapper,
            node().style(marker(20.0, 8.0)).animate_layout(TIMED),
        )?;
        let first = painted_marker(&mut tree)?;
        assert_eq!(first.origin().x(), 0.0);
        tree.reparent(if move_wrapper { wrapper } else { item }, right, 0)?;
        assert_eq!(painted_marker(&mut tree)?, first);
        assert_eq!(tree.layout_bounds(item)?, first);
        assert!(tree.frame_demand().style_animation);
        tick(&mut tree, 0)?;
        tick(&mut tree, 50)?;
        assert_eq!(painted_marker(&mut tree)?.origin().x(), 60.0);
        tick(&mut tree, 100)?;
        assert_eq!(painted_marker(&mut tree)?.origin().x(), 120.0);
        assert!(!tree.frame_demand().style_animation);
    }
    Ok(())
}

#[test]
fn clearing_parent_layout_motion_preserves_the_childs_current_trajectory() -> TestResult {
    let mut tree = window_tree()?;
    let root = tree.root();
    let parent = tree.mount(root, node().style(sized(100.0, 30.0)).animate_layout(TIMED))?;
    tree.mount(
        parent,
        node().style(marker(20.0, 8.0)).animate_layout(TIMED),
    )?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 0.0);
    tree.insert(root, 0, sized(120.0, 30.0))?;
    tree.insert(parent, 0, sized(20.0, 8.0))?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 0.0);
    tick(&mut tree, 0)?;
    tick(&mut tree, 50)?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 70.0);

    tree.set_layout_transition(parent, None)?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 70.0);
    assert!(tree.frame_demand().style_animation);
    tick(&mut tree, 75)?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 105.0);
    tick(&mut tree, 100)?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 140.0);
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn composite_translation_remains_additive_during_layout_motion_and_at_rest() -> TestResult {
    let mut tree = window_tree()?;
    let root = tree.root();
    let item = tree.mount(root, node().style(marker(40.0, 8.0)).animate_layout(TIMED))?;
    painted_marker(&mut tree)?;
    tree.insert(root, 0, sized(120.0, 8.0))?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 0.0);
    tick(&mut tree, 0)?;
    tick(&mut tree, 50)?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 60.0);
    tree.set_composite(item, Affine::new([1.0, 0.0, 0.0, 1.0, 24.0, 0.0]), 1.0)?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 84.0);
    tick(&mut tree, 75)?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 114.0);
    tick(&mut tree, 100)?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 144.0);
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn same_node_retarget_preserves_the_sampled_position_and_velocity() -> TestResult {
    let mut tree = window_tree()?;
    let root = tree.root();
    let item = tree.append(root, marker(40.0, 8.0))?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 0.0);
    tree.set_layout_transition(item, Some(TIMED))?;
    let spacer = tree.insert(root, 0, sized(120.0, 8.0))?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 0.0);
    tick(&mut tree, 0)?;
    tick(&mut tree, 50)?;
    let halfway = painted_marker(&mut tree)?.origin().x();
    assert_eq!(halfway, 60.0);

    tree.remove(spacer)?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), halfway);
    tick(&mut tree, 51)?;
    assert!(painted_marker(&mut tree)?.origin().x() > halfway);
    tick(&mut tree, 150)?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 0.0);
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn tab_indicator_remount_splices_the_moving_spring_across_three_parents() -> TestResult {
    let scope = Scope::new()?;
    let tabs = scope.run(|| Ok([signal(true)?, signal(false)?, signal(false)?]))?;
    let spring = MotionSpec::Spring(Spring::default());
    let mut tree = window_tree()?;
    for visible in tabs {
        let branch = show(visible, move || {
            Ok(node()
                .style(marker(40.0, 6.0))
                .shared_layout("tab-indicator", spring))
        });
        tree.mount(tree.root(), node().style(sized(120.0, 30.0)).child(branch))?;
    }
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 0.0);
    tabs[0].set(false)?;
    tabs[2].set(true)?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 0.0);
    tick(&mut tree, 0)?;
    tick(&mut tree, 179)?;
    let before = painted_marker(&mut tree)?.origin().x();
    tick(&mut tree, 180)?;
    let halfway = painted_marker(&mut tree)?.origin().x();
    assert!(
        halfway > 120.0 && halfway < 240.0,
        "spring reached {halfway}"
    );

    tabs[1].set(true)?;
    tabs[2].set(false)?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    let spliced = painted_marker(&mut tree)?.origin().x();
    assert!(
        (spliced - halfway).abs() < 1e-8,
        "{spliced} jumped from {halfway}"
    );
    assert!(tree.frame_demand().style_animation);
    tick(&mut tree, 181)?;
    let incoming = halfway - before;
    let outgoing = painted_marker(&mut tree)?.origin().x() - spliced;
    assert!(
        (outgoing - incoming).abs() < incoming * 0.1,
        "the shared spring changed speed from {incoming} to {outgoing} points per millisecond"
    );
    tick(&mut tree, 5_000)?;
    assert_eq!(
        painted_marker(&mut tree)?,
        Rect::new(120.0, 0.0, 160.0, 6.0)
    );
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn hidden_shared_element_hands_its_visible_box_to_the_next_frame() -> TestResult {
    check_hidden_handoff(false)?;
    check_hidden_handoff(true)
}

fn check_hidden_handoff(reduce_motion: bool) -> TestResult {
    let mut tree = window_tree()?;
    if reduce_motion {
        tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)?;
    }
    let root = tree.root();
    let left = tree.append(root, sized(120.0, 30.0))?;
    let right = tree.append(root, sized(120.0, 30.0))?;
    let old = tree.mount(
        left,
        node().style(marker(40.0, 8.0)).shared_layout("card", TIMED),
    )?;
    let first = painted_marker(&mut tree)?;

    let mut hidden = marker(40.0, 8.0);
    hidden.layout.display = Display::None;
    tree.set_style(old, hidden)?;
    tree.paint(VIEWPORT, 1.0)?;
    tick(&mut tree, 16)?;
    let new = tree.append(right, marker(60.0, 16.0))?;
    tree.set_shared_layout_id(new, Some("card"))?;
    tree.set_layout_transition(new, Some(TIMED))?;
    let last = Rect::new(120.0, 0.0, 180.0, 16.0);
    assert_eq!(
        painted_marker(&mut tree)?,
        if reduce_motion { last } else { first }
    );
    assert_eq!(tree.frame_demand().style_animation, !reduce_motion);
    tick(&mut tree, 32)?;
    tick(&mut tree, 132)?;
    assert_eq!(painted_marker(&mut tree)?, last);
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn shared_key_reused_after_two_frames_starts_at_its_own_layout_box() -> TestResult {
    let mut tree = window_tree()?;
    let root = tree.root();
    let old = tree.mount(
        root,
        node().style(marker(40.0, 8.0)).shared_layout("card", TIMED),
    )?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 0.0);
    tick(&mut tree, 0)?;
    tree.remove(old)?;
    tree.append(root, sized(120.0, 30.0))?;
    tree.paint(VIEWPORT, 1.0)?;
    tick(&mut tree, 16)?;
    tick(&mut tree, 32)?;

    tree.mount(
        root,
        node().style(marker(60.0, 8.0)).shared_layout("card", TIMED),
    )?;
    assert_eq!(painted_marker(&mut tree)?.origin().x(), 120.0);
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn reduced_motion_and_disabled_state_transitions_snap_active_and_new_layout_changes() -> TestResult
{
    for reduce_motion in [true, false] {
        let mut tree = window_tree()?;
        let root = tree.root();
        let item = tree.append(root, marker(40.0, 8.0))?;
        tree.set_layout_transition(item, Some(TIMED))?;
        painted_marker(&mut tree)?;
        let spacer = tree.insert(root, 0, sized(120.0, 20.0))?;
        assert_eq!(painted_marker(&mut tree)?.origin().x(), 0.0);
        tick(&mut tree, 0)?;
        tick(&mut tree, 50)?;
        assert_eq!(painted_marker(&mut tree)?.origin().x(), 60.0);

        if reduce_motion {
            tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)?;
        } else {
            tree.set_state_transitions_enabled(false)?;
        }
        assert!(!tree.frame_demand().style_animation);
        assert_eq!(painted_marker(&mut tree)?.origin().x(), 120.0);
        tree.remove(spacer)?;
        assert_eq!(painted_marker(&mut tree)?.origin().x(), 0.0);
        assert!(!tree.frame_demand().style_animation);
    }
    Ok(())
}

#[test]
fn shared_layout_explicit_capture_projects_a_visible_source_into_an_overlay() -> TestResult {
    let mut tree = window_tree()?;
    let source = tree.mount(
        tree.root(),
        node().style(sized(40.0, 30.0)).layout_id("inspect"),
    )?;
    assert!(!tree.capture_shared_layout(tree.root())?);
    tree.layout(VIEWPORT)?;
    assert!(tree.capture_shared_layout(source)?);
    let source_box = tree.bounds(source)?;
    let overlay = tree.mount(
        tree.root(),
        node()
            .style(marker(120.0, 80.0))
            .overlay(oxiview_core::OverlayOptions::modal())
            .shared_layout("inspect", TIMED),
    )?;
    assert_eq!(painted_marker(&mut tree)?, source_box);
    let target = tree.bounds(overlay)?;
    assert_ne!(target, source_box);
    tick(&mut tree, 0)?;
    tick(&mut tree, 50)?;
    let middle = painted_marker(&mut tree)?;
    assert_eq!(middle.size(), Size::new(80.0, 55.0));
    assert_eq!(middle.origin().x(), target.origin().x() * 0.5);
    tick(&mut tree, 100)?;
    assert_eq!(painted_marker(&mut tree)?, target);
    assert_eq!(tree.bounds(source)?, source_box);
    assert!(!tree.frame_demand().style_animation);
    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)?;
    assert!(!tree.capture_shared_layout(source)?);
    tree.remove(source)?;
    assert!(tree.capture_shared_layout(source).is_err());
    Ok(())
}
