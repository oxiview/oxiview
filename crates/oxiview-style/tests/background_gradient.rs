//! Validates gradient declarations, palette references and explicit clearing.

use oxiview_base::Color;
use oxiview_style::{
    GradientStop, InteractionState, LinearGradient, Style, StylePatch, Theme, ThemeEnvironment,
};

#[test]
fn gradient_rules_resolve_palette_tokens_keep_hard_edges_and_clear_explicitly()
-> Result<(), oxiview_style::ThemeError> {
    let theme = Theme::from_toml(
        r##"
        version = 1
        [tokens.colors]
        surface = "#303030"
        [dark.colors]
        surface = "#101010"
        [rules.panel]
        background_gradient = { angle = 180, stops = [{ at = 0.4, color = "@surface" }, { at = 0.4, color = "#E7E9F180" }] }
        [rules.panel.disabled]
        background_gradient = "none"
    "##,
    )?;
    let state = InteractionState::default();
    for (dark, channel) in [(false, 0x30), (true, 0x10)] {
        let env = ThemeEnvironment {
            dark,
            ..Default::default()
        };
        let mut style = Style::default();
        theme.resolve("panel", state, env).apply_to(&mut style);
        let expected = LinearGradient {
            angle_deg: 180.0,
            stops: vec![
                GradientStop {
                    position: 0.4,
                    color: Color::from_rgba8(channel, channel, channel, 255),
                },
                GradientStop {
                    position: 0.4,
                    color: Color::from_rgba8(0xE7, 0xE9, 0xF1, 0x80),
                },
            ],
        };
        assert_eq!(style.background_gradient.as_ref(), Some(&expected));
        assert!(style.validate().is_ok());
        theme
            .resolve(
                "panel",
                InteractionState {
                    disabled: true,
                    ..state
                },
                env,
            )
            .apply_to(&mut style);
        assert_eq!(style.background_gradient, None);
        let mut patch = StylePatch {
            background_gradient: Some(Some(expected)),
            ..Default::default()
        };
        patch.overlay(StylePatch {
            background_gradient: Some(None),
            ..Default::default()
        });
        assert_eq!(patch.background_gradient, Some(None));
    }
    Ok(())
}

#[test]
fn invalid_angles_positions_and_tokens_are_rejected_before_paint() {
    for (angle, positions) in [
        (f64::INFINITY, vec![0.0, 1.0]),
        (0.0, vec![0.0]),
        (0.0, vec![0.7, 0.6]),
        (0.0, vec![-0.1, 1.0]),
        (0.0, vec![0.0, f64::NAN]),
    ] {
        let stops = positions
            .into_iter()
            .map(|position| GradientStop {
                position,
                color: Color::from_rgba8(1, 2, 3, 255),
            })
            .collect();
        let patch = StylePatch {
            background_gradient: Some(Some(LinearGradient {
                angle_deg: angle,
                stops,
            })),
            ..Default::default()
        };
        assert!(patch.validate().is_err());
    }
    for (angle, stops, suffix) in [
        ("inf", "[]", "angle"),
        ("90", "[]", "stops"),
        (
            "90",
            "[{at=0.8,color='#000000'},{at=0.7,color='#ffffff'}]",
            "stops.1.at",
        ),
        (
            "90",
            "[{at=0,color='@missing'},{at=1,color='#ffffff'}]",
            "stops.0.color",
        ),
    ] {
        let source = format!(
            "version=1\n[rules.panel]\nbackground_gradient={{angle={angle},stops={stops}}}"
        );
        let error = Theme::from_toml(&source).unwrap_err();
        assert_eq!(
            error.key(),
            format!("rules.panel.background_gradient.{suffix}")
        );
    }
}
