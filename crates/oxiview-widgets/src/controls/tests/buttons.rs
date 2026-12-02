//! Button interaction, fallback themes, and loading presentation.

use super::*;

#[test]
fn button_uses_retained_activation_and_theme_state() -> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    tree.set_theme(Theme::from_toml(CONTROL_THEME)?)?;
    let invoked = Rc::new(Cell::new(0));
    let counter = invoked.clone();
    let button = Button::default();
    let id = tree.mount(
        tree.root(),
        button.view("Open", typography(), move || {
            counter.set(counter.get() + 1);
        }),
    )?;
    assert_eq!(button.node(), Some(id));
    let semantics = tree.semantics(id)?.ok_or("missing button semantics")?;
    assert_eq!(
        (&semantics.role, semantics.label.as_str(), semantics.busy),
        (&oxiview_core::SemanticRole::Button, "Open", false)
    );
    assert_eq!(semantics.actions, [ACTIVATE]);
    tree.layout(VIEWPORT)?;
    let position = point(tree.bounds(id)?, Point::new(6., 6.));
    send(
        &mut tree,
        WindowEvent::PointerMoved {
            position,
            timestamp: Duration::ZERO,
        },
    )?;
    assert!(tree.interaction_state(id)?.hovered);
    assert_eq!(tree.style(id)?.background, LinearPalette::light().container);
    send(&mut tree, pointer(position, true))?;
    assert!(tree.interaction_state(id)?.pressed);
    send(&mut tree, pointer(position, false))?;
    assert_eq!(invoked.get(), 1);

    send(&mut tree, key(KeyCode::Space, true))?;
    send(&mut tree, key(KeyCode::Space, false))?;
    assert_eq!(invoked.get(), 2);
    button.set_enabled(&mut tree, false)?;
    assert!(tree.interaction_state(id)?.disabled);
    assert_eq!(tree.style(id)?.opacity, LinearMetrics::DISABLED_OPACITY);
    assert!(!tree.invoke_action(id, ACTIVATE)?);
    send(&mut tree, pointer(position, true))?;
    send(&mut tree, pointer(position, false))?;
    assert_eq!(invoked.get(), 2);

    tree.set_theme(Theme::from_toml(
        r##"
        version = 1
        [rules.button]
        background = "#123456"
    "##,
    )?)?;
    assert_eq!(
        tree.style(id)?.background,
        oxiview_base::Color::from_rgba8(0x12, 0x34, 0x56, 255)
    );
    Ok(())
}

#[test]
fn mounting_and_installing_defaults_preserve_application_theme()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_base::Color;

    let mut tree = UiTree::with_text_system(system()?)?;
    let custom = Color::from_rgba8(0x12, 0x34, 0x56, 255);
    tree.set_theme(Theme::from_toml(
        "version = 1\n[rules.button]\nbackground = '#123456'",
    )?)?;
    let button = Button::default();
    let id = tree.mount(tree.root(), button.view("Continue", typography(), || {}))?;
    assert_eq!(tree.style(id)?.background, custom);
    install_theme(&mut tree)?;
    assert_eq!(tree.style(id)?.background, custom);
    assert_eq!(
        tree.style(id)?.border_color,
        LinearPalette::light().border_subtle
    );
    tree.set_appearance_mode(AppearanceMode::Dark)?;
    assert_eq!(tree.style(id)?.background, custom);
    assert_eq!(
        tree.style(id)?.border_color,
        LinearPalette::dark().border_subtle
    );
    tree.layout(VIEWPORT)?;
    tree.focus(id)?;
    let bounds = tree.bounds(id)?;
    let (stroke, width) =
        ring(&mut tree, LinearPalette::dark().focus_ring)?.ok_or("missing ring")?;
    assert_eq!(width, LinearMetrics::FOCUS_WIDTH);
    let [left, top, right, bottom] = bounds.edges();
    let center_offset = LinearMetrics::FOCUS_OUTSET + width / 2.;
    assert_eq!(
        stroke.edges(),
        [
            left - center_offset,
            top - center_offset,
            right + center_offset,
            bottom + center_offset
        ]
    );
    Ok(())
}

#[test]
fn controls_apply_default_theme_automatically_on_mount() -> Result<(), Box<dyn std::error::Error>> {
    use oxiview_base::Color;

    let mut tree = UiTree::with_text_system(system()?)?;
    assert!(!tree.has_theme_fallback());
    let button = Button::default();
    let id = tree.mount(tree.root(), button.view("Continue", typography(), || {}))?;
    assert!(tree.has_theme_fallback());
    assert!(!install_theme(&mut tree)?);
    assert_eq!(tree.style(id)?.background, LinearPalette::light().elevated);
    assert_eq!(
        tree.style(id)?.border_color,
        LinearPalette::light().border_subtle
    );
    tree.layout(VIEWPORT)?;
    tree.focus(id)?;
    let bounds = tree.bounds(id)?;
    let (stroke, width) =
        ring(&mut tree, LinearPalette::light().focus_ring)?.ok_or("missing ring")?;
    assert_eq!(width, LinearMetrics::FOCUS_WIDTH);
    let [left, top, right, bottom] = bounds.edges();
    let center_offset = LinearMetrics::FOCUS_OUTSET + width / 2.;
    assert_eq!(
        stroke.edges(),
        [
            left - center_offset,
            top - center_offset,
            right + center_offset,
            bottom + center_offset
        ]
    );

    let custom = Color::from_rgba8(0x12, 0x34, 0x56, 255);
    tree.set_theme(Theme::from_toml(
        "version = 1\n[rules.button]\nbackground = '#123456'",
    )?)?;
    assert_eq!(tree.style(id)?.background, custom);
    assert_eq!(
        tree.style(id)?.border_color,
        LinearPalette::light().border_subtle
    );
    let (stroke, _) = ring(&mut tree, LinearPalette::light().focus_ring)?.ok_or("missing ring")?;
    assert_eq!(stroke.edges()[0], left - center_offset);

    let mut preset = UiTree::with_text_system(system()?)?;
    preset.set_theme(Theme::from_toml(
        "version = 1\n[rules.button]\nbackground = '#123456'",
    )?)?;
    let preset_button = Button::default();
    let preset_id = preset.mount(
        preset.root(),
        preset_button.view("Continue", typography(), || {}),
    )?;
    assert!(preset.has_theme_fallback());
    assert_eq!(preset.style(preset_id)?.background, custom);
    assert_eq!(
        preset.style(preset_id)?.border_color,
        LinearPalette::light().border_subtle
    );
    Ok(())
}

#[test]
fn loading_buttons_inherit_app_disabled_rules_and_honor_variant_overrides()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_base::Color;

    let mut tree = UiTree::with_text_system(system()?)?;
    install_theme(&mut tree)?;
    tree.set_state_transitions_enabled(false)?;
    tree.set_theme(Theme::from_toml(
        r##"
        version = 1
        [rules.button]
        background = "#112233"
        [rules.button.disabled]
        background = "#223344"
        border_color = "#445566"
        opacity = 0.67
        [rules.button-primary.disabled]
        background = "#223344"
        border_color = "#445566"
        opacity = 0.67
        [rules.button-primary-loading]
        background = "#778899"
        "##,
    )?)?;
    let standard = Button::default();
    let primary = Button::default();
    let standard_id = tree.mount(tree.root(), standard.view("Save", typography(), || {}))?;
    let primary_id = tree.mount(
        tree.root(),
        primary.primary_view("Publish", typography(), || {}),
    )?;
    let custom_border = Color::from_rgba8(0x44, 0x55, 0x66, 255);
    let disabled_fill = Color::from_rgba8(0x22, 0x33, 0x44, 255);
    let primary_loading_fill = Color::from_rgba8(0x77, 0x88, 0x99, 255);
    for (button, id, fill) in [
        (standard, standard_id, disabled_fill),
        (primary, primary_id, primary_loading_fill),
    ] {
        button.set_loading(&mut tree, true)?;
        let row = tree.children(id)?[0];
        let &[indicator, label] = tree.children(row)? else {
            return Err("expected one spinner and a label".into());
        };
        button.set_loading(&mut tree, true)?;
        assert_eq!(tree.children(row)?, &[indicator, label]);
        assert_eq!(button.node(), Some(id));
        assert!(tree.interaction_state(id)?.disabled);
        assert_eq!(tree.style(id)?.background, fill);
        assert_eq!(tree.style(id)?.border_color, custom_border);
        assert_eq!(tree.style(id)?.opacity, 0.67);
        button.set_enabled(&mut tree, false)?;
        button.set_loading(&mut tree, false)?;
        assert!(tree.interaction_state(id)?.disabled);
        assert_eq!(tree.style(id)?.background, disabled_fill);
        assert!(!tree.contains(indicator));
        button.set_enabled(&mut tree, true)?;
        assert!(!tree.interaction_state(id)?.disabled);
        assert_eq!(tree.style(id)?.opacity, 1.);
    }
    assert_eq!(
        tree.style(standard_id)?.background,
        Color::from_rgba8(0x11, 0x22, 0x33, 255)
    );
    assert_eq!(
        tree.style(primary_id)?.background,
        LinearPalette::light().accent
    );
    Ok(())
}

#[test]
fn loading_buttons_stay_opaque_in_the_legacy_and_fallback_installations()
-> Result<(), Box<dyn std::error::Error>> {
    for legacy in [true, false] {
        let mut tree = UiTree::with_text_system(system()?)?;
        if legacy {
            tree.set_theme(Theme::from_toml(CONTROL_THEME)?)?;
        } else {
            install_theme(&mut tree)?;
        }
        let standard = Button::default();
        let primary = Button::default();
        let standard_id = tree.mount(tree.root(), standard.view("Save", typography(), || {}))?;
        let primary_id = tree.mount(
            tree.root(),
            primary.primary_view("Publish", typography(), || {}),
        )?;
        for (button, id) in [(standard, standard_id), (primary, primary_id)] {
            button.set_loading(&mut tree, true)?;
            assert_eq!(tree.style(id)?.opacity, 1.);
        }
    }
    Ok(())
}

#[test]
fn primary_button_uses_readable_hover_and_preserves_loading_geometry()
-> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    install_theme(&mut tree)?;
    tree.set_state_transitions_enabled(false)?;
    let parent = offset_parent(&mut tree)?;
    let button = Button::default();
    let presses = Rc::new(Cell::new(0));
    let record = presses.clone();
    let id = tree.mount(
        parent,
        button.primary_view("Publish report", typography(), move || {
            record.set(record.get() + 1);
        }),
    )?;
    tree.layout(VIEWPORT)?;
    let button_bounds = tree.bounds(id)?;
    assert_eq!(
        button_bounds.size().height(),
        LinearMetrics::COMFORTABLE_CONTROL_MIN
    );
    assert_eq!(tree.style(id)?.background, LinearPalette::light().accent);
    let position = point(button_bounds, Point::new(6., 6.));
    send(
        &mut tree,
        WindowEvent::PointerMoved {
            position,
            timestamp: Duration::ZERO,
        },
    )?;
    assert_eq!(
        tree.style(id)?.background,
        LinearPalette::light().accent_hover
    );
    tree.set_appearance_mode(AppearanceMode::Dark)?;
    assert_eq!(tree.style(id)?.background, LinearPalette::dark().accent);
    assert_eq!(
        tree.style(id)?.border_color,
        LinearPalette::dark().accent_hover
    );
    assert!(tree.invoke_action(id, ACTIVATE)?);
    assert_eq!(presses.get(), 1);

    send(&mut tree, pointer(position, true))?;
    assert!(tree.interaction_state(id)?.pressed);
    assert_eq!(
        tree.style(id)?.background,
        LinearPalette::dark().accent_pressed
    );
    assert_eq!(
        tree.style(id)?.border_color,
        LinearPalette::dark().accent_pressed
    );
    assert!(tree.style(id)?.box_shadow.is_empty());
    button.set_loading(&mut tree, true)?;
    send(&mut tree, pointer(position, false))?;
    assert_eq!(presses.get(), 1);
    tree.layout(VIEWPORT)?;
    assert_eq!(tree.bounds(id)?, button_bounds);
    let loading_sem = tree.semantics(id)?.ok_or("missing button semantics")?;
    assert!(loading_sem.busy);
    assert_eq!(loading_sem.actions, [ACTIVATE]);
    let (row, label) = assert_primary_loading_content(&mut tree, id, button_bounds)?;
    assert!(!tree.invoke_action(id, ACTIVATE)?);
    send(&mut tree, pointer(position, true))?;
    send(&mut tree, pointer(position, false))?;
    assert_eq!(presses.get(), 1);

    button.set_enabled(&mut tree, false)?;
    button.set_loading(&mut tree, false)?;
    tree.layout(VIEWPORT)?;
    assert_eq!(tree.bounds(id)?, button_bounds);
    assert!(!tree.contains(row));
    assert_eq!(tree.children(id)?, &[label]);
    assert!(!tree.invoke_action(id, ACTIVATE)?);
    button.set_enabled(&mut tree, true)?;
    assert!(tree.invoke_action(id, ACTIVATE)?);
    assert_eq!(presses.get(), 2);
    Ok(())
}

fn assert_primary_loading_content(
    tree: &mut UiTree,
    id: NodeId,
    button_bounds: Rect,
) -> Result<(NodeId, NodeId), Box<dyn std::error::Error>> {
    let row = tree.children(id)?[0];
    let &[indicator, label] = tree.children(row)? else {
        return Err("expected a leading indicator and the visible button label".into());
    };
    assert_eq!(tree.text_source(label)?, "Publish report");
    let label_bounds = tree.bounds(label)?;
    assert!((label_bounds.edges()[0] - tree.bounds(indicator)?.edges()[2] - 6.).abs() < 1e-4);
    let [left, _, right, _] = button_bounds.edges();
    assert!(
        (tree.bounds(indicator)?.edges()[0] + label_bounds.edges()[2] - left - right).abs() < 1e-4
    );
    button_ink::label_transform(tree, LinearPalette::dark().on_accent)?;
    assert_eq!(
        tree.bounds(indicator)?.size(),
        Size::new(LinearMetrics::ICON_SM, LinearMetrics::ICON_SM)
    );
    let spinner_bounds = tree.bounds(indicator)?;
    assert_contained(
        button_bounds,
        spinner_bounds,
        oxiview_base::Affine::IDENTITY,
    );
    button_ink::assert_spinner_arc(tree, LinearPalette::dark().on_accent, Some(spinner_bounds))?;
    Ok((row, label))
}

#[test]
fn loading_rotation_respects_reduce_motion_and_releases_frame_demand()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_core::ReducedMotionPolicy;

    let mut tree = UiTree::with_text_system(system()?)?;
    install_theme(&mut tree)?;
    tree.set_state_transitions_enabled(false)?;
    let button = Button::default();
    tree.mount(tree.root(), button.view("Save", typography(), || {}))?;

    button.set_loading(&mut tree, true)?;
    assert!(tree.frame_demand().style_animation);
    tree.advance_style_transitions(Duration::from_millis(100))?;
    let first = spinner_transform(&mut tree)?;
    tree.advance_style_transitions(Duration::from_millis(280))?;
    let quarter = spinner_transform(&mut tree)?;
    assert!(quarter.coefficients()[0].abs() < 1e-6);
    assert_ne!(quarter, first);
    tree.advance_style_transitions(Duration::from_millis(820))?;
    assert_eq!(spinner_transform(&mut tree)?, first);
    button.set_loading(&mut tree, false)?;
    assert!(!tree.frame_demand().style_animation);

    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)?;
    button.set_loading(&mut tree, true)?;
    assert!(!tree.frame_demand().style_animation);
    let still = spinner_transform(&mut tree)?;
    tree.advance_style_transitions(Duration::from_millis(550))?;
    assert_eq!(spinner_transform(&mut tree)?, still);
    button.set_loading(&mut tree, false)?;
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn button_signal_bindings_sync_loading_and_preserve_disabled_state()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_core::SemanticRole;
    use oxiview_reactive::signal;
    use std::rc::Rc;

    let mut tree = UiTree::with_text_system(system()?)?;
    let enabled = signal(true)?;
    let loading = signal(false)?;
    let clicks = Rc::new(Cell::new(0_u32));
    let clicks_cb = Rc::clone(&clicks);
    let button = Button::default();
    let view = button.primary_view("Deploy", typography(), move || {
        clicks_cb.set(clicks_cb.get() + 1);
    });
    let view = button.bind_enabled(view, enabled);
    let view = button.bind_loading(view, loading);
    let id = tree.mount(tree.root(), view)?;

    assert!(!tree.interaction_state(id)?.disabled);
    assert!(tree.invoke_action(id, ACTIVATE)?);
    assert_eq!(clicks.get(), 1);

    loading.set(true)?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    let sem = tree.semantics(id)?.ok_or("missing button semantics")?;
    assert_eq!(sem.role, SemanticRole::Button);
    assert!(sem.busy);
    assert_eq!(sem.actions, [ACTIVATE]);
    assert!(tree.interaction_state(id)?.disabled);
    assert!(!tree.invoke_action(id, ACTIVATE)?);

    // Disabling via signal while loading is active keeps button disabled after loading clears.
    enabled.set(false)?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    loading.set(false)?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    let sem = tree.semantics(id)?.ok_or("missing button semantics")?;
    assert!(!sem.busy);
    assert_eq!(sem.actions, [ACTIVATE]);
    assert!(tree.interaction_state(id)?.disabled);
    assert!(!tree.invoke_action(id, ACTIVATE)?);

    enabled.set(true)?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert!(!tree.interaction_state(id)?.disabled);
    assert!(tree.invoke_action(id, ACTIVATE)?);
    assert_eq!(clicks.get(), 2);
    Ok(())
}
