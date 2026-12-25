//! Tests border gradient validation, style patching, and theme resolution.

use oxiview_base::{Color, Point};
use oxiview_style::{
    BackgroundGradient, GradientStop, InteractionState, LinearGradient, Style, StyleError,
    StylePatch, Theme, ThemeEnvironment,
};

fn stop(position: f64, color: Color) -> GradientStop {
    GradientStop { position, color }
}

fn sample_radial_gradient() -> BackgroundGradient {
    BackgroundGradient::Radial {
        start_center: Point::new(8.0, 8.0),
        start_radius: 0.0,
        end_center: Point::new(32.0, 32.0),
        end_radius: 48.0,
        stops: vec![
            stop(0.0, Color::from_rgba8(255, 255, 255, 255)),
            stop(1.0, Color::from_rgba8(64, 128, 255, 255)),
        ],
    }
}

#[test]
fn border_gradient_validates_geometry_and_stops() {
    let mut style = Style {
        border_gradient: Some(sample_radial_gradient()),
        ..Style::default()
    };
    assert_eq!(style.validate(), Ok(()));
    assert_eq!(sample_radial_gradient().validate(), Ok(()));

    let invalid = LinearGradient {
        angle_deg: f64::NAN,
        stops: vec![
            stop(0.0, Color::from_rgba8(255, 0, 0, 255)),
            stop(1.0, Color::from_rgba8(0, 0, 255, 255)),
        ],
    };
    assert!(invalid.validate().is_err());
    style.border_gradient = Some(invalid);
    assert_eq!(
        style.validate(),
        Err(StyleError {
            property: "border_gradient"
        })
    );

    style.border_gradient = Some(LinearGradient {
        angle_deg: 90.0,
        stops: vec![stop(0.0, Color::from_rgba8(255, 0, 0, 255))],
    });
    assert_eq!(
        style.validate(),
        Err(StyleError {
            property: "border_gradient"
        })
    );
}

#[test]
fn border_gradient_patch_overlays_applies_and_clears() {
    let gradient = sample_radial_gradient();
    let mut patch = StylePatch::default().with_border_gradient(gradient.clone());
    patch.overlay(StylePatch::default());
    let mut style = Style::default();
    patch.apply_to(&mut style);
    assert_eq!(style.border_gradient, Some(gradient));

    patch.overlay(StylePatch {
        border_gradient: Some(None),
        ..StylePatch::default()
    });
    patch.apply_to(&mut style);
    assert_eq!(style.border_gradient, None);
}

#[test]
fn theme_parses_and_clears_border_gradient() {
    let theme = Theme::from_toml(
        r##"
version = 1
[tokens.colors]
edge_bright = "#ffffff"
edge_dim = "#22446680"

[rules.card]
border_gradient = { angle = 135, stops = [{ at = 0.0, color = "@edge_bright" }, { at = 1.0, color = "@edge_dim" }] }

[rules.card.disabled]
border_gradient = "none"
"##,
    )
    .expect("valid border_gradient theme");

    let normal = theme.resolve(
        "card",
        InteractionState::default(),
        ThemeEnvironment::default(),
    );
    let expected = LinearGradient {
        angle_deg: 135.0,
        stops: vec![
            stop(0.0, Color::from_rgba8(255, 255, 255, 255)),
            stop(1.0, Color::from_rgba8(0x22, 0x44, 0x66, 0x80)),
        ],
    };
    assert_eq!(normal.border_gradient, Some(Some(expected)));

    let disabled = theme.resolve(
        "card",
        InteractionState {
            disabled: true,
            ..InteractionState::default()
        },
        ThemeEnvironment::default(),
    );
    assert_eq!(disabled.border_gradient, Some(None));
}
