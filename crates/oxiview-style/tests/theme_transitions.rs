//! Destination-state transition declarations in version 1 themes.

use oxiview_style::{
    InteractionState, Theme, ThemeError, ThemeStyle,
    motion::{Easing, MotionSpec},
};
use std::time::Duration;

fn declaration(value: &str) -> Result<ThemeStyle, ThemeError> {
    let theme = Theme::from_toml(&format!("version = 1\n[rules.card]\ntransition = {value}"))?;
    Ok(theme.resolve("card", Default::default(), Default::default()))
}

fn timed(duration_ms: u64, easing: Easing) -> MotionSpec {
    MotionSpec::Timed {
        duration: Duration::from_millis(duration_ms),
        easing,
    }
}

#[test]
fn transition_timed_rules_resolve_named_and_custom_easing() -> Result<(), ThemeError> {
    for (name, easing) in [
        ("linear", Easing::Linear),
        ("ease-in", Easing::EaseIn),
        ("ease-out", Easing::EaseOut),
        ("ease-in-out", Easing::EaseInOut),
    ] {
        let style = declaration(&format!("{{ duration_ms = 240, easing = '{name}' }}"))?;
        assert_eq!(style.transition, Some(Some(timed(240, easing))));
    }
    let custom = declaration("{ duration_ms = 120.5, easing = [0.5, 0, 1, 0.2] }")?;
    assert_eq!(
        custom.transition,
        Some(Some(MotionSpec::Timed {
            duration: Duration::from_micros(120_500),
            easing: Easing::cubic_bezier([0.5, 0.0, 1.0, 0.2]).unwrap(),
        }))
    );
    assert_eq!(
        declaration("{ duration_ms = 0, easing = 'linear' }")?.transition,
        Some(Some(timed(0, Easing::Linear)))
    );
    Ok(())
}

#[test]
fn transition_spring_rules_use_response_and_damping_ratio() -> Result<(), ThemeError> {
    let snappy = declaration("{ spring = 'snappy' }")?.transition;
    assert_eq!(
        snappy,
        declaration("{ response_ms = 220, damping_ratio = 0.82 }")?.transition
    );
    let style = declaration("{ response_ms = 310, damping_ratio = 1.2 }")?;
    let Some(Some(MotionSpec::Spring(spring))) = style.transition else {
        panic!("expected a spring transition");
    };
    let omega = (spring.stiffness / spring.mass).sqrt();
    assert!((1000.0 * std::f64::consts::TAU / omega - 310.0).abs() < 1e-12);
    assert!((spring.damping / (2.0 * spring.mass * omega) - 1.2).abs() < 1e-12);
    Ok(())
}

#[test]
fn transition_state_rules_inherit_override_and_disable() -> Result<(), ThemeError> {
    let theme = Theme::from_toml(
        r#"
        version = 1
        [rules.button]
        transition = { duration_ms = 180, easing = "ease-out" }
        [rules.button.hovered]
        scale = 1.1
        [rules.button.pressed]
        transition = { duration_ms = 60, easing = "ease-in" }
        [rules.button.disabled]
        transition = "none"
    "#,
    )?;
    let mut state = InteractionState::default();
    let resolve = |state| {
        theme
            .resolve("button", state, Default::default())
            .transition
    };
    let base = Some(Some(timed(180, Easing::EaseOut)));
    assert_eq!(resolve(state), base);
    state.hovered = true;
    assert_eq!(resolve(state), base);
    state.pressed = true;
    assert_eq!(resolve(state), Some(Some(timed(60, Easing::EaseIn))));
    state.disabled = true;
    assert_eq!(resolve(state), Some(None));
    state.disabled = false;
    state.pressed = false;
    assert_eq!(resolve(state), base);
    assert_eq!(
        theme.resolve("other", state, Default::default()).transition,
        None
    );
    Ok(())
}

#[test]
fn transition_invalid_rule_identifies_offending_declaration() {
    for (value, suffix) in [
        ("'auto'", ""),
        ("42", ""),
        ("{ duration_ms = -1, easing = 'linear' }", ".duration_ms"),
        (
            "{ duration_ms = -1e-310, easing = 'linear' }",
            ".duration_ms",
        ),
        ("{ duration_ms = nan, easing = 'linear' }", ".duration_ms"),
        ("{ duration_ms = inf, easing = 'linear' }", ".duration_ms"),
        ("{ duration_ms = 1e100, easing = 'linear' }", ".duration_ms"),
        ("{ easing = 'ease-out' }", ".duration_ms"),
        ("{ duration_ms = 60 }", ".easing"),
        ("{ duration_ms = 60, easing = 'smooth' }", ".easing"),
        ("{ duration_ms = 60, easing = [0, 0, 1] }", ".easing"),
        ("{ duration_ms = 60, easing = [0, nan, 1, 1] }", ".easing"),
        ("{ duration_ms = 60, easing = [0, 0, 1.1, 1] }", ".easing"),
        ("{ duration_ms = 60, easing = [0, 0, '1', 1] }", ".easing"),
        ("{ spring = 'bouncy' }", ".spring"),
        ("{ spring = 'snappy', duration_ms = 120 }", ".duration_ms"),
        ("{ response_ms = 400 }", ".damping_ratio"),
        ("{ response_ms = 0, damping_ratio = 0.8 }", ".response_ms"),
        (
            "{ response_ms = 1e-300, damping_ratio = 1 }",
            ".response_ms",
        ),
        (
            "{ response_ms = 100, damping_ratio = nan }",
            ".damping_ratio",
        ),
        ("{ response_ms = 100, damping_ratio = 0 }", ".damping_ratio"),
        (
            "{ response_ms = 100, damping_ratio = 1e308 }",
            ".damping_ratio",
        ),
    ] {
        let error = declaration(value).unwrap_err();
        assert_eq!(
            error.key(),
            format!("rules.card.transition{suffix}"),
            "{value}: {error}"
        );
    }
}
