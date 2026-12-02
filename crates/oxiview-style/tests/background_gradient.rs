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

#[test]
fn radial_and_sweep_rules_resolve_geometry_and_dynamic_stop_colors()
-> Result<(), oxiview_style::ThemeError> {
    use oxiview_base::Point;
    use oxiview_style::BackgroundGradient;

    let theme = Theme::from_toml(
        r##"
        version = 1
        [tokens.colors]
        glow = "#ddeeff80"
        [dark.colors]
        glow = "#88aaff60"
        [rules.panel.background_gradient]
        kind = "radial"
        start_center = [-3.5, 4]
        start_radius = 0
        end_center = [5, 6]
        end_radius = 12.5
        stops = [{at=0,color="@glow"},{at=1,color="#00000000"}]
        [rules.panel.hovered.background_gradient]
        kind = "sweep"
        center = [12, 8.5]
        start_angle = -1
        end_angle = 4
        stops = [{at=0,color="@glow"},{at=1,color="#00000000"}]
        "##,
    )?;
    let environment = ThemeEnvironment {
        dark: true,
        ..Default::default()
    };
    let stops = vec![
        GradientStop {
            position: 0.0,
            color: Color::from_rgba8(0x88, 0xaa, 0xff, 0x60),
        },
        GradientStop {
            position: 1.0,
            color: Color::from_rgba8(0, 0, 0, 0),
        },
    ];
    for (hovered, expected) in [
        (
            false,
            BackgroundGradient::Radial {
                start_center: Point::new(-3.5, 4.0),
                start_radius: 0.0,
                end_center: Point::new(5.0, 6.0),
                end_radius: 12.5,
                stops: stops.clone(),
            },
        ),
        (
            true,
            BackgroundGradient::Sweep {
                center: Point::new(12.0, 8.5),
                start_angle: -1.0,
                end_angle: 4.0,
                stops,
            },
        ),
    ] {
        let state = InteractionState {
            hovered,
            ..Default::default()
        };
        let mut style = Style::default();
        theme
            .resolve("panel", state, environment)
            .apply_to(&mut style);
        assert_eq!(style.background_gradient, Some(expected));
        assert!(style.validate().is_ok());
    }
    Ok(())
}

#[test]
fn malformed_gradient_geometry_reports_the_offending_theme_key() {
    let stops = "stops=[{at=0,color='#000000'},{at=1,color='#ffffff'}]";
    for (geometry, field) in [
        ("kind='conic'", "kind"),
        ("kind=42", "kind"),
        (
            "kind='radial',start_center=[0,0],start_radius=-1",
            "start_radius",
        ),
        (
            "kind='radial',start_center=[0,0],start_radius=0,end_center=[inf,1]",
            "end_center",
        ),
        ("kind='radial',start_center=[0]", "start_center"),
        (
            "kind='sweep',center=[0,0],start_angle=1,end_angle=1",
            "end_angle",
        ),
        (
            "kind='sweep',center=[0,0],start_angle=0,end_angle=-1",
            "end_angle",
        ),
        (
            "kind='sweep',center=[0,0],start_angle=nan,end_angle=1",
            "start_angle",
        ),
        ("kind='linear',angle=90,center=[0,0]", "center"),
    ] {
        let theme = format!("version=1\n[rules.panel]\nbackground_gradient={{{geometry},{stops}}}");
        assert_eq!(
            Theme::from_toml(&theme).unwrap_err().key(),
            format!("rules.panel.background_gradient.{field}")
        );
    }
}

#[test]
fn blend_modes_resolve_known_theme_names_and_allow_explicit_normal_override()
-> Result<(), oxiview_style::ThemeError> {
    use oxiview_style::BlendMode;

    let mut style = Style::default();
    assert_eq!(style.blend_mode, BlendMode::Normal);
    for (name, mode) in [
        ("normal", BlendMode::Normal),
        ("multiply", BlendMode::Multiply),
        ("screen", BlendMode::Screen),
        ("overlay", BlendMode::Overlay),
        ("darken", BlendMode::Darken),
        ("lighten", BlendMode::Lighten),
        ("plus-lighter", BlendMode::PlusLighter),
    ] {
        let theme = Theme::from_toml(&format!("version=1\n[rules.panel]\nblend_mode='{name}'"))?;
        let resolved = theme.resolve("panel", Default::default(), Default::default());
        assert_eq!(resolved.blend_mode, Some(mode));
        resolved.apply_to(&mut style);
        assert_eq!(style.blend_mode, mode);
        let mut patch = StylePatch {
            blend_mode: Some(mode),
            ..Default::default()
        };
        patch.overlay(StylePatch::default());
        assert_eq!(patch.blend_mode, Some(mode));
        patch.overlay(StylePatch {
            blend_mode: Some(BlendMode::Normal),
            ..Default::default()
        });
        patch.apply_to(&mut style);
        assert_eq!(style.blend_mode, BlendMode::Normal);
    }
    let invalid = Theme::from_toml("version=1\n[rules.panel]\nblend_mode='lighter'").unwrap_err();
    assert_eq!(invalid.key(), "rules.panel.blend_mode");
    Ok(())
}

#[test]
fn style_validation_rejects_invalid_typed_gradient_geometry() {
    use oxiview_base::Point;
    use oxiview_style::BackgroundGradient;

    let stops = vec![
        GradientStop {
            position: 0.0,
            color: Color::from_rgba8(0, 0, 0, 0),
        },
        GradientStop {
            position: 1.0,
            color: Color::from_rgba8(255, 255, 255, 255),
        },
    ];
    let radial = |x, r| BackgroundGradient::Radial {
        start_center: Point::new(x, 0.0),
        start_radius: 0.0,
        end_center: Point::new(1.0, 2.0),
        end_radius: r,
        stops: stops.clone(),
    };
    let sweep = |y, a, b| BackgroundGradient::Sweep {
        center: Point::new(0.0, y),
        start_angle: a,
        end_angle: b,
        stops: stops.clone(),
    };
    for gradient in [
        radial(f64::NAN, 1.0),
        radial(0.0, -1.0),
        radial(0.0, f64::INFINITY),
        sweep(f64::NAN, 0.0, 1.0),
        sweep(0.0, 0.0, 0.0),
        sweep(0.0, 1.0, 0.0),
        sweep(0.0, 0.0, f64::INFINITY),
    ] {
        let style = Style {
            background_gradient: Some(gradient),
            ..Default::default()
        };
        assert_eq!(
            style.validate().unwrap_err().property,
            "background_gradient"
        );
    }
}
