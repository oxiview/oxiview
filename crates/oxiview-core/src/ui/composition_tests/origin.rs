//! Checks that style scale shares its pivot across retained Scene updates and input routing.

use super::*;
use crate::{Action, FocusPolicy, node};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey};
use oxiview_style::{StylePatch, Theme, TransformOrigin};

fn close(actual: Point, expected: Point) {
    assert!((actual.x() - expected.x()).abs() < 1e-10, "{actual:?}");
    assert!((actual.y() - expected.y()).abs() < 1e-10, "{actual:?}");
}

#[test]
fn pressed_theme_scale_contracts_about_center_and_restores_cached_geometry()
-> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::new()?;
    tree.set_theme(Theme::from_toml(
        "version = 1\n[rules.button.pressed]\nscale = 0.98",
    )?)?;
    tree.set_state_transitions_enabled(false)?;
    let button = tree.mount(
        tree.root(),
        node()
            .theme_type("button")
            .focusable(FocusPolicy::Tab)
            .on_action(Action::new("test.activate", "Activate"), |_, _, _| {})
            .activate_with("test.activate")
            .style_patch(StylePatch {
                layout: absolute(10.0, 20.0, 100.0, 50.0).layout.into(),
                background: Some(red()),
                transform_origin: Some(TransformOrigin::CENTER),
                ..Default::default()
            }),
    )?;
    tree.focus(button)?;
    let before = tree.paint(VIEWPORT, 1.0)?;
    let diagnostics = tree.diagnostics();
    let center = Point::new(60.0, 45.0);
    let edge = Point::new(10.5, 45.0);
    assert_eq!(tree.hit_test(edge)?, Some(button));
    for pressed in [true, false] {
        tree.dispatch(
            &WindowEvent::Key {
                code: KeyCode::Space,
                logical: LogicalKey::Named(KeyCode::Space),
                modifiers: KeyModifiers::default(),
                pressed,
                repeat: false,
                timestamp: Duration::from_millis(1),
            },
            VIEWPORT,
            |_, _, _| {},
        )?;
        let scene = tree.paint(VIEWPORT, 1.0)?;
        let transform = color_draws(&scene)[0].1;
        if pressed {
            assert_eq!(tree.style(button)?.scale, 0.98);
            close(transform.transform_point(center), center);
            close(
                transform.transform_point(Point::new(10.0, 20.0)),
                Point::new(11.0, 20.5),
            );
            assert_ne!(tree.hit_test(edge)?, Some(button));
            assert_eq!(tree.hit_test(center)?, Some(button));
            close(
                tree.pointer_local_position(button, center)?,
                Point::new(50.0, 25.0),
            );
        } else {
            assert_eq!(tree.style(button)?.scale, 1.0);
            assert_eq!(scene.scene, before.scene);
            assert_eq!(tree.hit_test(edge)?, Some(button));
        }
    }
    assert_eq!(tree.diagnostics().scene_builds, diagnostics.scene_builds);
    assert_eq!(tree.diagnostics().layout_passes, diagnostics.layout_passes);
    Ok(())
}

#[test]
fn animated_scale_resolves_against_current_size_then_rotates_and_translates() -> Result<(), UiError>
{
    let mut tree = UiTree::new()?;
    let mut style = absolute(0.0, 0.0, 100.0, 40.0);
    style.layout.width = Length::Percent(0.5);
    style.background = red();
    style.transform_origin = TransformOrigin::new(Length::Percent(0.5), Length::Points(5.0));
    style.transform = Affine::new([0.0, 1.0, -1.0, 0.0, 7.0, -2.0]);
    let node = tree.append(tree.root(), style.clone())?;
    tree.paint(VIEWPORT, 1.0)?;
    style.scale = 0.0;
    tree.transition_style(
        node,
        style,
        MotionSpec::Timed {
            duration: Duration::from_millis(100),
            easing: Easing::Linear,
        },
    )?;
    tree.advance_style_transitions(Duration::ZERO)?;
    tree.advance_style_transitions(Duration::from_millis(50))?;
    for width in [200.0, 120.0] {
        let snapshot = tree.paint(Size::new(width, 120.0), 1.0)?;
        let transform = color_draws(&snapshot)[0].1;
        let anchor = Point::new(width * 0.25, 5.0);
        close(
            transform.transform_point(anchor),
            Point::new(anchor.x() + 7.0, 3.0),
        );
        close(
            transform.transform_point(Point::default()),
            Point::new(anchor.x() + 9.5, 3.0 - anchor.x() * 0.5),
        );
    }
    tree.advance_style_transitions(Duration::from_millis(100))?;
    assert_ne!(tree.hit_test(Point::new(37.0, 3.0))?, Some(node));
    Ok(())
}
