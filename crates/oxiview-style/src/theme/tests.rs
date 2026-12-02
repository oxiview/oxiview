use crate::{InteractionState, StateVariant, Theme, ThemeEnvironment, ThemeError};

#[test]
fn compound_selectors_require_every_state_and_preserve_lower_priority_properties()
-> Result<(), ThemeError> {
    let theme = Theme::from_toml(
        r#"
        version = 1
        [rules.chip]
        opacity = 0.1
        [rules.chip.checked]
        opacity = 0.2
        scale = 1.1
        [rules.chip.hovered]
        opacity = 0.3
        [rules.chip.checked.hovered]
        opacity = 0.4
        [rules.chip.checked.hovered.focused]
        opacity = 0.5
        [rules.chip.disabled]
        opacity = 0.6
        [rules.chip.disabled.selected]
        opacity = 0.7
    "#,
    )?;
    let mut state = InteractionState::default();
    let resolve = |state| theme.resolve("chip", state, ThemeEnvironment::default());

    assert_eq!(resolve(state).opacity, Some(0.1));
    state.hovered = true;
    assert_eq!(resolve(state).opacity, Some(0.3));
    state.hovered = false;
    state.checked = true;
    assert_eq!(resolve(state).opacity, Some(0.2));
    state.hovered = true;
    assert_eq!(resolve(state).opacity, Some(0.4));
    assert_eq!(resolve(state).scale, Some(1.1));
    state.focused = true;
    assert_eq!(resolve(state).opacity, Some(0.5));
    state.disabled = true;
    assert_eq!(resolve(state).opacity, Some(0.6));
    state.selected = true;
    assert_eq!(resolve(state).opacity, Some(0.7));
    Ok(())
}

#[test]
fn equal_specificity_uses_state_priority_independently_of_selector_spelling()
-> Result<(), ThemeError> {
    let compile = |lower: &str, higher: &str| {
        Theme::from_toml(&format!(
            "version = 1\n[rules.tab.{lower}]\nscale = 1.5\n[rules.tab.{higher}]\nscale = 2.0"
        ))
    };
    let theme = compile("focus-within.selected", "group_hovered.focused")?;
    assert_eq!(
        theme,
        compile("selected.focus_within", "focused.group-hovered")?
    );
    let state = InteractionState {
        focus_within: true,
        group_hovered: true,
        selected: true,
        focused: true,
        ..Default::default()
    };
    assert_eq!(
        theme
            .resolve("tab", state, ThemeEnvironment::default())
            .scale,
        Some(2.0)
    );
    assert!(theme.uses_state("tab", StateVariant::GroupHovered));
    assert!(!theme.uses_state("tab", StateVariant::Invalid));
    assert!(!theme.uses_state("label", StateVariant::Focused));
    Ok(())
}

#[test]
fn invalid_compound_selectors_report_the_offending_path() {
    for (rule, path) in [
        (
            "[rules.field.invalid.unknown]\nscale = 1",
            "invalid.unknown",
        ),
        (
            "[rules.field.invalid.focused]\nscale = 'bad'",
            "invalid.focused.scale",
        ),
        (
            "[rules.field.focus_within.focus-within]\nscale = 1",
            "focus_within.focus-within",
        ),
        (
            "[rules.field.checked.pressed]\nscale = 1\n[rules.field.pressed.checked]\nscale = 2",
            "pressed.checked",
        ),
    ] {
        let source = format!("version = 1\n{rule}");
        assert_eq!(
            Theme::from_toml(&source).unwrap_err().key(),
            format!("rules.field.{path}")
        );
    }
}

#[test]
fn focus_within_ring_visibility_follows_the_winning_ring_declaration() -> Result<(), ThemeError> {
    let theme = Theme::from_linear_toml(
        r#"
        version = 1
        [rules.field]
        focus_ring = { color = "@focus_ring", width = 2 }
        [rules.field.invalid.focus_within]
        focus_ring = { color = "@error", width = 3 }
        [rules.field.invalid.focus_within.hovered]
        opacity = 0.9
        [rules.field.disabled]
        focus_ring = { color = "@text_muted", width = 1 }
    "#,
    )?;
    let resolve = |state| theme.resolve("field", state, ThemeEnvironment::default());
    let mut state = InteractionState {
        focus_within: true,
        ..Default::default()
    };
    let ordinary = resolve(state);
    assert_eq!(ordinary.focus_ring.map(|ring| ring.width), Some(2.0));
    assert!(!ordinary.focus_ring_on_focus_within);
    state.invalid = true;
    state.hovered = true;
    let within = resolve(state);
    assert_eq!(within.focus_ring.map(|ring| ring.width), Some(3.0));
    assert!(within.focus_ring_on_focus_within);
    state.disabled = true;
    let disabled = resolve(state);
    assert_eq!(disabled.focus_ring.map(|ring| ring.width), Some(1.0));
    assert!(!disabled.focus_ring_on_focus_within);
    Ok(())
}
