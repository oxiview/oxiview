//! Samples theme-declared state transitions on a painted tree with virtual presentation times.

use oxiview_base::{Point, Size};
use oxiview_core::{NodeId, UiTree, node};
use oxiview_platform::{SystemPreferences, WindowEvent};
use oxiview_style::{
    InteractionState, LayoutPatch, Length, StylePatch, Theme,
    motion::{Motion, MotionSpec},
};
use std::time::Duration;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const VIEWPORT: Size = Size::new(80.0, 60.0);
const SELECTABLE: &str = "
    version = 1
    [rules.chip]
    transition = { duration_ms = 180, easing = 'linear' }
    [rules.chip.selected]
    transition = { response_ms = 220, damping_ratio = 0.82 }
    blur = 8
";

fn mount_chip(theme: Theme) -> TestResult<(UiTree, NodeId)> {
    let mut tree = UiTree::new()?;
    tree.set_theme(theme)?;
    let chip = tree.mount(
        tree.root(),
        node().theme_type("chip").style_patch(StylePatch {
            layout: LayoutPatch {
                width: Some(Length::Points(60.0)),
                height: Some(Length::Points(40.0)),
                ..Default::default()
            },
            ..Default::default()
        }),
    )?;
    tree.paint(VIEWPORT, 1.0)?;
    Ok((tree, chip))
}

fn hover(tree: &mut UiTree, at: Duration) -> TestResult {
    tree.dispatch(
        &WindowEvent::PointerMoved {
            position: Point::new(20.0, 20.0),
            timestamp: at,
        },
        VIEWPORT,
        |_, _, _| {},
    )?;
    Ok(())
}

#[test]
fn hovered_role_uses_its_declared_240ms_curve_for_visual_properties() -> TestResult {
    let source = "
        version = 1
        [rules.chip]
        transition = { duration_ms = 240, easing = 'ease-in-out' }
        background = '#000000'
        background_gradient = { angle = 90, stops = [{at = 0, color = '#000000'}, {at = 1, color = '#ffffff'}] }
        [rules.chip.hovered]
        background = '#ffffff'
        background_gradient = { angle = 90, stops = [{at = 0, color = '#ffffff'}, {at = 1, color = '#000000'}] }
        box_shadow = [{color = '#ff0000'}, {color = '#0000ff'}]
        border_radii = 8
        blur = 16
        backdrop_blur = 32
        scale = 1.5
        opacity = 0.5
    ";
    for theme in [Theme::from_toml(source)?, Theme::from_linear_toml(source)?] {
        let (mut tree, chip) = mount_chip(theme)?;
        hover(&mut tree, Duration::from_millis(10))?;
        assert_eq!(tree.style(chip)?.blur, 0.0);
        tree.advance_style_transitions(Duration::from_millis(70))?;
        // One quarter of a smoothstep leg covers 5/32 of the distance.
        let progress = 5.0 / 32.0;
        let style = tree.style(chip)?;
        assert_eq!(style.blur, 16.0 * progress);
        assert_eq!(style.backdrop_blur, 32.0 * progress);
        assert_eq!(style.scale, 1.0 + 0.5 * progress);
        assert_eq!(style.opacity, 1.0 - 0.5 * progress);
        assert_eq!(style.border_radii.values(), [8.0 * progress; 4]);
        assert_eq!(f64::from(style.background.to_srgb()[0]), progress);
        let gradient = style
            .background_gradient
            .as_ref()
            .ok_or("missing gradient")?;
        assert_eq!(f64::from(gradient.stops()[0].color.to_srgb()[0]), progress);
        assert_eq!(style.box_shadow.len(), 2);
        for layer in &style.box_shadow {
            assert_eq!(f64::from(layer.color.to_srgb()[3]), progress);
        }
        tree.advance_style_transitions(Duration::from_millis(249))?;
        assert!(tree.frame_demand().style_animation);
        tree.advance_style_transitions(Duration::from_millis(250))?;
        assert_eq!(tree.style(chip)?.blur, 16.0);
        assert!(!tree.frame_demand().style_animation);
    }
    Ok(())
}

#[test]
fn selected_role_samples_its_spring_and_returns_with_its_base_duration() -> TestResult {
    let theme = Theme::from_toml(SELECTABLE)?;
    let selected = InteractionState {
        selected: true,
        ..Default::default()
    };
    let Some(Some(spec @ MotionSpec::Spring(_))) = theme
        .resolve("chip", selected, Default::default())
        .transition
    else {
        return Err("expected the selected role to resolve a spring".into());
    };
    let mut expected = Motion::new(0.0)?;
    expected.retarget(8.0, spec, Duration::ZERO)?;
    let (mut tree, chip) = mount_chip(theme)?;
    tree.set_selected(chip, true)?;
    for elapsed_ms in [0, 20, 110, 240, 2_000] {
        let elapsed = Duration::from_millis(elapsed_ms);
        tree.advance_style_transitions(elapsed)?;
        let sample = expected.sample(elapsed);
        assert_eq!(tree.style(chip)?.blur, sample.value);
        assert_eq!(tree.frame_demand().style_animation, sample.active);
    }
    assert!(!tree.frame_demand().style_animation);
    tree.set_selected(chip, false)?;
    for (at, blur) in [(2010, 8.0), (2100, 4.0), (2190, 0.0)] {
        tree.advance_style_transitions(Duration::from_millis(at))?;
        assert_eq!(tree.style(chip)?.blur, blur);
    }
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn selected_rule_retimes_a_running_hover_without_losing_velocity() -> TestResult {
    let (mut tree, chip) = mount_chip(Theme::from_toml(
        "version = 1
        [rules.chip]
        transition = { duration_ms = 240, easing = 'linear' }
        [rules.chip.hovered]
        blur = 12
        [rules.chip.hovered.selected]
        transition = { duration_ms = 60, easing = 'linear' }",
    )?)?;
    hover(&mut tree, Duration::ZERO)?;
    tree.advance_style_transitions(Duration::from_millis(120))?;
    tree.set_selected(chip, true)?;
    assert_eq!(tree.style(chip)?.blur, 6.0);
    tree.advance_style_transitions(Duration::from_millis(150))?;
    // The new leg starts at 50 points/s and has 60 ms to cover the remaining six points.
    assert_eq!(tree.style(chip)?.blur, 8.625);
    tree.advance_style_transitions(Duration::from_millis(180))?;
    assert_eq!(tree.style(chip)?.blur, 12.0);
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn transition_none_settles_an_active_leg_even_when_its_target_is_unchanged() -> TestResult {
    let (mut tree, chip) = mount_chip(Theme::from_toml(
        "version = 1
        [rules.chip]
        transition = { duration_ms = 240, easing = 'linear' }
        [rules.chip.hovered]
        blur = 8
        [rules.chip.hovered.selected]
        transition = 'none'",
    )?)?;
    hover(&mut tree, Duration::ZERO)?;
    tree.advance_style_transitions(Duration::from_millis(120))?;
    assert_eq!(tree.style(chip)?.blur, 4.0);
    assert!(tree.frame_demand().style_animation);
    tree.set_selected(chip, true)?;
    assert_eq!(tree.style(chip)?.blur, 8.0);
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn motion_preferences_settle_the_active_spring_and_snap_future_state_changes() -> TestResult {
    for reduce_motion in [true, false] {
        let (mut tree, chip) = mount_chip(Theme::from_toml(SELECTABLE)?)?;
        tree.set_selected(chip, true)?;
        tree.advance_style_transitions(Duration::ZERO)?;
        tree.advance_style_transitions(Duration::from_millis(30))?;
        assert!((0.0..8.0).contains(&tree.style(chip)?.blur));
        assert!(tree.frame_demand().style_animation);
        if reduce_motion {
            tree.set_system_preferences(SystemPreferences {
                reduced_motion: Some(true),
                ..Default::default()
            })?;
        } else {
            tree.set_state_transitions_enabled(false)?;
        }
        assert_eq!(tree.style(chip)?.blur, 8.0);
        assert!(!tree.frame_demand().style_animation);
        tree.set_selected(chip, false)?;
        assert_eq!(tree.style(chip)?.blur, 0.0);
        assert!(!tree.frame_demand().style_animation);
    }
    Ok(())
}

#[test]
fn gradient_with_fewer_target_stops_animates_its_trailing_stop_until_settled() -> TestResult {
    let theme = Theme::from_toml(
        "version = 1
        [rules.chip]
        transition = { duration_ms = 240, easing = [0.25, 0.5, 0.75, 1.0] }
        background_gradient = { angle = 90, stops = [{at=0,color='#000000'}, {at=0.5,color='#ffffff'}, {at=1,color='#000000'}] }
        [rules.chip.hovered]
        background_gradient = { angle = 90, stops = [{at=0,color='#000000'}, {at=0.5,color='#ffffff'}] }",
    )?;
    let hovered = InteractionState {
        hovered: true,
        ..Default::default()
    };
    let target = theme
        .resolve("chip", hovered, Default::default())
        .background_gradient
        .flatten()
        .ok_or("missing target gradient")?;
    let (mut tree, chip) = mount_chip(theme)?;
    hover(&mut tree, Duration::ZERO)?;
    let mut previous_red = 0.0;
    for at in [60, 120, 180] {
        tree.advance_style_transitions(Duration::from_millis(at))?;
        let gradient = tree
            .style(chip)?
            .background_gradient
            .as_ref()
            .ok_or("missing gradient")?;
        let [_, _, tail] = gradient.stops() else {
            return Err("expected the trailing stop until the transition settles".into());
        };
        let red = f64::from(tail.color.to_srgb()[0]);
        assert!(previous_red < red && red < 1.0);
        previous_red = red;
        if at == 120 {
            // At parameter 1/2 this Bézier has x = 1/2 and y = 11/16.
            assert!((red - 11.0 / 16.0).abs() < 1e-6);
        }
        assert!(tree.frame_demand().style_animation);
    }
    tree.advance_style_transitions(Duration::from_millis(240))?;
    assert_eq!(
        tree.style(chip)?.background_gradient.as_ref(),
        Some(&target)
    );
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}
