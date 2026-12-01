use super::*;
use crate::{FocusPolicy, TextStyle, TextSystem, node, text};
use oxiview_base::{Point, Size};
use oxiview_platform::WindowEvent;
use oxiview_style::motion::MotionSpec;
use oxiview_style::{Edges, LayoutPatch, Length, motion::Easing};
use std::{cell::RefCell, time::Duration};

const VIEW: Size = Size::new(120.0, 100.0);

#[test]
fn legacy_nodes_keep_their_original_style_without_interaction_allocations()
-> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::new()?;
    let root = tree.root();
    let style = Style {
        background: Color::from_rgba8(0x88, 0x33, 0x55, 0xff),
        ..Style::default()
    };
    let legacy = tree.mount(
        root,
        node().children((0..256).map(|_| node().style(style.clone()))),
    )?;
    let themed = tree.mount(
        root,
        node()
            .theme_type("button")
            .focusable(crate::FocusPolicy::Tab),
    )?;
    tree.focus(themed)?;
    assert!(tree.set_theme(Theme::from_toml(
        "version = 1\n[rules.button.focused]\nbackground = '#334499'"
    )?)?);
    assert_eq!(tree.visual.theme.consumers.len(), 1);
    for &id in tree.children(legacy)? {
        assert_eq!(tree.interaction_state(id)?, InteractionState::default());
        let node = tree.node(id)?;
        assert_eq!(node.style, style);
        assert!(
            !tree.interaction.node_interactions.contains(id.slot)
                && !tree
                    .interaction
                    .interaction_signals
                    .borrow()
                    .contains(id.slot)
        );
        assert!(!tree.visual.node_styles.contains(id.slot));
    }
    assert!(
        !tree
            .interaction
            .interaction_signals
            .borrow()
            .contains(themed.slot)
    );
    Ok(())
}

#[test]
fn a_base_focus_ring_only_affects_paint_while_keyboard_focus_is_visible()
-> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::new()?;
    let id = tree.mount(
        tree.root(),
        node()
            .theme_type("button")
            .focusable(crate::FocusPolicy::Tab),
    )?;
    let theme = Theme::from_toml(
        "version = 1\n[rules.button]\nfocus_ring = { color = '#123456', width = 2 }",
    )?;
    let ring = |tree: &UiTree| -> Result<Option<FocusRing>, UiError> {
        tree.node(id)?;
        Ok(tree
            .visual
            .node_styles
            .get(id.slot)
            .and_then(|style| style.focus_ring.map(|positioned| positioned.ring)))
    };
    assert!(!tree.set_theme(theme)?);
    assert_eq!(ring(&tree)?, None);
    tree.focus(id)?;
    assert!(ring(&tree)?.is_some());
    tree.dispatch(
        &oxiview_platform::WindowEvent::ActivationChanged {
            active: false,
            timestamp: std::time::Duration::ZERO,
        },
        oxiview_base::Size::new(50.0, 50.0),
        |_, _, _| {},
    )?;
    assert_eq!(tree.focused_node(), Some(id));
    assert_eq!(ring(&tree)?, None);
    Ok(())
}

#[test]
fn a_preparation_failure_preserves_the_entire_installed_revision()
-> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::new()?;
    let mut fonts = TextSystem::without_system_fonts();
    fonts.register_font(
        include_bytes!("../../../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec(),
    )?;
    tree.set_text_system(Rc::new(RefCell::new(fonts)));
    let panel = tree.mount(tree.root(), node().theme_type("panel"))?;
    let label = tree.mount(
        panel,
        text(
            "Theme",
            TextStyle {
                family: Some("Noto Sans".into()),
                ..Default::default()
            },
        )
        .theme_type("label"),
    )?;
    let original = Theme::from_toml(
        "version = 1\n[rules.panel]\nbackground = '#23344a'\n[rules.label]\ntext_size = 16",
    )?;
    let next = Theme::from_toml(
        "version = 1\n[rules.panel]\nbackground = '#774411'\n[rules.label]\ntext_size = 21",
    )?;
    tree.set_theme(original.clone())?;
    let previous = tree.style(panel)?.background;
    let revision = std::mem::replace(&mut tree.node_mut(label)?.content_revision, u64::MAX);
    assert_eq!(
        tree.set_theme(next.clone()),
        Err(UiError::RevisionExhausted)
    );
    assert_eq!(tree.style(panel)?.background, previous);
    assert_eq!(tree.visual.theme.theme, original);
    tree.node_mut(label)?.content_revision = revision;
    assert!(tree.set_theme(next)?);
    assert_eq!(
        tree.style(panel)?.background,
        Color::from_rgba8(0x77, 0x44, 0x11, 255)
    );
    Ok(())
}

#[test]
fn changing_theme_type_preserves_local_declarations_and_live_state()
-> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::new()?;
    tree.set_theme_fallback(Theme::from_linear_toml(
        "version = 1\n[rules.button]\nbackground = '@base'\n[rules.button.focused]\nbackground = '@canvas'\n[rules.button-selected]\nbackground = '@accent_container'\n[rules.button-selected.focused]\nbackground = '@container_high'\nfocus_ring = { color = '@text_primary', width = 2 }",
    )?)?;
    let root = tree.root();
    let local_border = Color::from_rgba8(1, 2, 3, 255);
    let id = tree.mount(
        root,
        node()
            .theme_type("button")
            .focusable(FocusPolicy::Tab)
            .style_patch(StylePatch {
                layout: control_size(),
                border_color: Some(local_border),
                ..StylePatch::default()
            })
            .style_variant(
                StateVariant::Hovered,
                StylePatch {
                    opacity: Some(0.75),
                    ..StylePatch::default()
                },
            ),
    )?;
    let peer = tree.mount(root, node().theme_type("button"))?;
    tree.paint(VIEW, 1.0)?;
    hover_at(&mut tree, 10)?;
    tree.focus(id)?;
    let state = tree.interaction_state(id)?;
    assert!(state.hovered && state.focused);
    assert_eq!(tree.parent(id)?, Some(root));

    assert!(tree.set_theme_type(id, "button-selected")?);
    assert!(!tree.set_theme_type(id, "button-selected")?);
    for name in ["", "two words", "button.selected", "sélection"] {
        assert!(matches!(
            tree.set_theme_type(id, name),
            Err(UiError::Style(_))
        ));
    }
    assert_eq!(tree.children(root)?, &[id, peer]);
    assert_eq!(tree.focused_node(), Some(id));
    assert_eq!(tree.interaction_state(id)?, state);
    assert_eq!(
        tree.style(id)?.background,
        LinearPalette::light().container_high
    );
    assert_eq!(tree.style(id)?.border_color, local_border);
    assert_eq!(tree.style(id)?.opacity, 0.75);
    assert_eq!(tree.style(id)?.layout.width, Length::Points(60.0));
    assert!(!tree.frame_demand().style_animation);
    assert_eq!(tree.visual.theme.consumers.len(), 2);
    for (consumer, group) in &tree.visual.theme.consumers {
        let expected = match consumer.role.widget.as_ref() {
            "button" => peer,
            "button-selected" => id,
            other => panic!("unexpected consumer {other}"),
        };
        assert_eq!(group.nodes, HashSet::from([expected]));
    }

    assert!(tree.set_appearance_mode(AppearanceMode::Dark)?);
    let palette = LinearPalette::dark();
    assert_eq!(tree.style(id)?.background, palette.container_high);
    assert_eq!(tree.style(peer)?.background, palette.base);
    assert_eq!(
        tree.current_style_target(id)?
            .ring
            .map(|ring| ring.ring.color),
        Some(palette.text_primary)
    );
    Ok(())
}

#[test]
fn theme_variants_layer_app_roles_over_only_the_active_fallback_role()
-> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::new()?;
    let root = tree.root();
    tree.set_state_transitions_enabled(false)?;
    tree.set_theme_fallback(Theme::from_toml(
        r##"
        version = 1
        [rules.option]
        padding = 9
        [rules.option-selected]
        background = "#102030"
        border_radii = 7
        [rules.option-selected.focused]
        focus_ring = { color = "#405060", width = 2, offset = -2 }
        "##,
    )?)?;
    let app = r##"
        version = 1
        [rules.option]
        background = "#223344"
        [rules.option.focused]
        background = "#445566"
        focus_ring = { color = "#aabbcc", width = 3, offset = 4 }
        [rules.option.disabled]
        opacity = 0.6
        [rules.option-selected]
        background = "#667788"
    "##;
    tree.set_theme(Theme::from_toml(app)?)?;
    let local_border = Color::from_rgba8(0, 1, 2, 255);
    let selected = tree.mount(
        root,
        node()
            .theme_variant("option", "option-selected")
            .focusable(FocusPolicy::Tab)
            .style_patch(StylePatch {
                layout: control_size(),
                border_color: Some(local_border),
                ..StylePatch::default()
            }),
    )?;
    let variant_fill = Color::from_rgba8(0x66, 0x77, 0x88, 255);
    let base_fill = Color::from_rgba8(0x22, 0x33, 0x44, 255);
    assert_eq!(tree.style(selected)?.background, variant_fill);
    assert_eq!(
        tree.style(selected)?.layout.padding,
        Style::default().layout.padding
    );
    assert_eq!(
        tree.style(selected)?.border_radii,
        oxiview_base::CornerRadii::uniform(7.)
    );
    assert_eq!(tree.current_style_target(selected)?.ring, None);
    tree.focus(selected)?;
    let inherited_ring = PositionedFocusRing {
        ring: FocusRing {
            color: Color::from_rgba8(0xaa, 0xbb, 0xcc, 255),
            width: 3.,
        },
        offset: 4.,
    };
    assert_eq!(
        tree.current_style_target(selected)?.ring,
        Some(inherited_ring)
    );
    assert_eq!(tree.style(selected)?.background, variant_fill);
    assert_eq!(tree.style(selected)?.border_color, local_border);
    assert!(!tree.set_theme_variant(selected, "option", "option-selected")?);

    assert_variant_ring_overrides(&mut tree, selected, app, inherited_ring)?;
    tree.dispatch(
        &WindowEvent::ActivationChanged {
            active: false,
            timestamp: Duration::ZERO,
        },
        VIEW,
        |_, _, _| {},
    )?;
    assert_eq!(tree.focused_node(), Some(selected));
    assert_eq!(tree.current_style_target(selected)?.ring, None);
    assert!(tree.set_theme_type(selected, "option")?);
    assert_eq!(tree.style(selected)?.background, base_fill);
    assert_eq!(
        tree.style(selected)?.layout.padding,
        Edges::all(Length::Points(9.))
    );
    assert_eq!(tree.current_style_target(selected)?.ring, None);
    tree.set_disabled(selected, true)?;
    assert!(tree.set_theme_variant(selected, "option", "option-selected")?);
    assert_eq!(tree.style(selected)?.background, variant_fill);
    assert_eq!(tree.style(selected)?.opacity, 0.6);
    assert_eq!(tree.style(selected)?.border_color, local_border);
    assert_eq!(tree.children(root)?, &[selected]);

    assert_invalid_theme_variants_rejected(&mut tree, selected);

    assert!(!tree.set_theme_variant(selected, "option", "option-selected")?);
    assert_eq!(tree.children(root)?, &[selected]);
    Ok(())
}

fn assert_invalid_theme_variants_rejected(tree: &mut UiTree, selected: NodeId) {
    let root = tree.root();
    for (base, variant) in [("bad base", "option-selected"), ("option", "bad variant")] {
        assert!(matches!(
            tree.set_theme_variant(selected, base, variant),
            Err(UiError::Style(_))
        ));
        assert!(matches!(
            tree.mount(root, node().theme_variant(base, variant)),
            Err(UiError::Style(_))
        ));
    }
}

fn assert_variant_ring_overrides(
    tree: &mut UiTree,
    selected: NodeId,
    app: &str,
    inherited_ring: PositionedFocusRing,
) -> Result<(), Box<dyn std::error::Error>> {
    tree.set_theme(Theme::from_toml(&format!(
        "{app}\n[rules.option-selected.focused]\nfocus_ring = {{ color = '#405060', width = 0, offset = -2 }}"
    ))?)?;
    assert_eq!(tree.current_style_target(selected)?.ring, None);
    tree.set_theme(Theme::from_toml(app)?)?;
    assert!(tree.set_theme_type(selected, "option-selected")?);
    assert_eq!(
        tree.current_style_target(selected)?
            .ring
            .map(|ring| ring.offset),
        Some(-2.)
    );
    assert!(tree.set_theme_variant(selected, "option", "option-selected")?);
    assert_eq!(
        tree.current_style_target(selected)?.ring,
        Some(inherited_ring)
    );
    Ok(())
}

#[test]
fn changing_theme_type_rolls_back_a_resolution_failure() -> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::new()?;
    tree.set_theme(Theme::from_linear_toml(
        "version = 1\n[rules.label]\nbackground = '@base'\ntext_size = 14\n[rules.large]\nbackground = '@elevated'\ntext_size = 30",
    )?)?;
    let mut fonts = TextSystem::without_system_fonts();
    fonts.register_font(
        include_bytes!("../../../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec(),
    )?;
    tree.set_text_system(Rc::new(RefCell::new(fonts)));
    let id = tree.mount(
        tree.root(),
        text(
            "Theme",
            TextStyle {
                family: Some("Noto Sans".into()),
                ..TextStyle::default()
            },
        )
        .theme_type("label"),
    )?;
    let revision = std::mem::replace(&mut tree.node_mut(id)?.content_revision, u64::MAX);
    assert_eq!(
        tree.set_theme_type(id, "large"),
        Err(UiError::RevisionExhausted)
    );
    assert_eq!(
        tree.set_theme_variant(id, "label", "large"),
        Err(UiError::RevisionExhausted)
    );
    assert!(!tree.set_theme_type(id, "label")?);
    assert_eq!(tree.style(id)?.background, LinearPalette::light().base);
    assert_eq!(tree.visual.theme.consumers.len(), 1);
    let key = tree
        .visual
        .theme
        .consumers
        .keys()
        .next()
        .expect("label consumer");
    assert_eq!(key.role.widget.as_ref(), "label");
    assert!(key.role.base.is_none());
    assert!(tree.visual.theme.consumers[key].nodes.contains(&id));

    tree.node_mut(id)?.content_revision = revision;
    assert!(tree.set_appearance_mode(AppearanceMode::Dark)?);
    assert_eq!(tree.style(id)?.background, LinearPalette::dark().base);
    assert!(tree.set_theme_variant(id, "label", "large")?);
    assert_eq!(tree.style(id)?.background, LinearPalette::dark().elevated);
    Ok(())
}

#[test]
fn attaching_a_theme_type_keeps_the_plain_nodes_complete_style()
-> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::new()?;
    tree.set_theme(Theme::from_linear_toml(
        "version = 1\n[rules.button]\nbackground = '@elevated'\nfocus_ring = { color = '@focus_ring', width = 2 }",
    )?)?;
    let id = tree.mount(tree.root(), node().focusable(FocusPolicy::Tab))?;
    tree.focus(id)?;
    let mut complete = tree.style(id)?.clone();
    complete.background = Color::from_rgba8(4, 5, 6, 255);
    tree.transition_style(
        id,
        complete.clone(),
        MotionSpec::Timed {
            duration: Duration::from_millis(200),
            easing: Easing::Linear,
        },
    )?;
    assert_ne!(tree.style(id)?, &complete);
    assert!(tree.set_theme_type(id, "button")?);
    assert_eq!(tree.style(id)?, &complete);
    assert_eq!(tree.focused_node(), Some(id));
    assert!(tree.current_style_target(id)?.ring.is_some());
    Ok(())
}

#[test]
fn linear_named_roles_use_80_ms_ease_out_and_step_layout() -> Result<(), Box<dyn std::error::Error>>
{
    let rules = "version = 1\n[rules.button]\nbackground = '#000000'\n[rules.button.hovered]\nbackground = '#ffffff'\npadding = 12";
    let linear = Theme::from_linear_toml(rules)?;
    let generic = Theme::from_toml(rules)?;
    let unrelated = Theme::from_linear_toml("version = 1\n[rules.other]\nbackground = '@base'")?;
    for (theme, fallback, duration) in [
        (linear.clone(), Theme::default(), 80),
        (Theme::default(), linear, 80),
        (unrelated, generic, 160),
    ] {
        let mut tree = UiTree::new()?;
        tree.set_theme(theme)?;
        tree.set_theme_fallback(fallback)?;
        let id = mount_control(&mut tree)?;
        let initial = tree.style(id)?.clone();
        let target_padding = Edges::all(Length::Points(12.0));

        hover_at(&mut tree, 10)?;
        let steps_layout = duration == 80;
        let expected_padding = if steps_layout {
            target_padding
        } else {
            initial.layout.padding
        };
        assert_eq!(tree.style(id)?.layout.padding, expected_padding);
        assert_eq!(tree.style(id)?.background, initial.background);

        tree.advance_style_transitions(Duration::from_millis(10 + duration / 2))?;
        assert_eq!(
            tree.style(id)?.background.to_srgb(),
            [0.75, 0.75, 0.75, 1.0]
        );
        assert_eq!(
            tree.style(id)?.layout.padding,
            if steps_layout {
                target_padding
            } else {
                Edges::all(Length::Points(9.0))
            }
        );
        tree.advance_style_transitions(Duration::from_millis(9 + duration))?;
        assert!(tree.frame_demand().style_animation);
        tree.advance_style_transitions(Duration::from_millis(10 + duration))?;
        assert!(!tree.frame_demand().style_animation);
        assert_eq!(
            tree.style(id)?.background,
            Color::from_rgba8(255, 255, 255, 255)
        );
        assert_eq!(tree.style(id)?.layout.padding, target_padding);
    }
    Ok(())
}

#[test]
fn automatic_linear_state_discards_an_in_flight_layout_channel()
-> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::new()?;
    tree.set_theme(Theme::from_linear_toml(
        "version = 1\n[rules.button]\nbackground = '#000000'",
    )?)?;
    let id = mount_control(&mut tree)?;
    let mut target = tree.style(id)?.clone();
    target.layout.padding = Edges::all(Length::Points(12.0));
    target.background = Color::from_rgba8(255, 255, 255, 255);
    tree.transition_style(
        id,
        target.clone(),
        MotionSpec::Timed {
            duration: Duration::from_millis(100),
            easing: Easing::Linear,
        },
    )?;
    tree.advance_style_transitions(Duration::from_millis(10))?;
    tree.advance_style_transitions(Duration::from_millis(35))?;
    assert_eq!(
        tree.style(id)?.layout.padding,
        Edges::all(Length::Points(3.0))
    );
    let color = tree.style(id)?.background;

    hover_at(&mut tree, 35)?;
    assert!(tree.interaction_state(id)?.hovered);
    assert_eq!(tree.style(id)?.layout.padding, target.layout.padding);
    assert_eq!(tree.style(id)?.background, color);
    tree.advance_style_transitions(Duration::from_millis(60))?;
    assert_eq!(tree.style(id)?.layout.padding, target.layout.padding);
    assert_eq!(tree.style(id)?.background.to_srgb(), [0.5, 0.5, 0.5, 1.0]);
    Ok(())
}

fn mount_control(tree: &mut UiTree) -> Result<NodeId, UiError> {
    let id = tree.mount(
        tree.root(),
        node().theme_type("button").style_patch(StylePatch {
            layout: control_size(),
            ..StylePatch::default()
        }),
    )?;
    tree.paint(VIEW, 1.0)?;
    Ok(id)
}

fn control_size() -> LayoutPatch {
    LayoutPatch {
        width: Some(Length::Points(60.0)),
        height: Some(Length::Points(40.0)),
        ..LayoutPatch::default()
    }
}

#[test]
fn theme_fallback_presence_follows_a_non_default_fallback() -> Result<(), Box<dyn std::error::Error>>
{
    let mut tree = UiTree::new()?;
    assert!(!tree.has_theme_fallback());
    tree.set_theme_fallback(Theme::from_toml(
        "version = 1\n[rules.panel]\nbackground = '#23344a'\n",
    )?)?;
    assert!(tree.has_theme_fallback());
    Ok(())
}

fn hover_at(tree: &mut UiTree, millis: u64) -> Result<(), UiError> {
    tree.dispatch(
        &WindowEvent::PointerMoved {
            position: Point::new(8.0, 8.0),
            timestamp: Duration::from_millis(millis),
        },
        VIEW,
        |_, _, _| {},
    )?;
    Ok(())
}
