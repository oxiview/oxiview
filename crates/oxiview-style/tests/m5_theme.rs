//! Versioned theme validation and typed rule resolution.

use oxiview_base::{Color, CornerRadii};
use oxiview_style::linear::LinearPalette;
use oxiview_style::{
    BoxShadow, Edges, FocusRing, InteractionState, Length, PointerCursor, Style, StylePatch, Theme,
    ThemeEnvironment,
};

#[test]
fn theme_widget_types_enumerates_only_declared_rules_in_lexical_order()
-> Result<(), oxiview_style::ThemeError> {
    let theme = Theme::from_toml(
        "version = 1\n[tokens.spacing]\ngap = 4\n[rules.toolbar]\n[rules.button_label.focused]",
    )?;
    assert_eq!(
        theme.widget_types().collect::<Vec<_>>(),
        ["button_label", "toolbar"]
    );
    Ok(())
}

#[test]
fn cursor_names_resolve_and_invalid_values_report_the_declaration()
-> Result<(), oxiview_style::ThemeError> {
    let theme =
        |value: &str| Theme::from_toml(&format!("version = 1\n[rules.grip]\ncursor = {value}"));
    for (name, expected) in [
        ("default", Some(PointerCursor::Default)),
        ("pointer", Some(PointerCursor::Hand)),
        ("hand", Some(PointerCursor::Hand)),
        ("text", Some(PointerCursor::Text)),
        ("not-allowed", Some(PointerCursor::NotAllowed)),
        ("col-resize", Some(PointerCursor::ColResize)),
        ("row-resize", Some(PointerCursor::RowResize)),
        ("crosshair", Some(PointerCursor::Crosshair)),
        ("grab", Some(PointerCursor::Grab)),
        ("grabbing", Some(PointerCursor::Grabbing)),
        ("auto", None),
    ] {
        let resolved =
            theme(&format!("'{name}'"))?.resolve("grip", Default::default(), Default::default());
        assert_eq!(resolved.cursor, Some(expected), "{name}");
    }
    for invalid in ["'unknown'", "3"] {
        assert_eq!(theme(invalid).unwrap_err().key(), "rules.grip.cursor");
    }
    Ok(())
}

#[test]
fn cursor_state_rule_and_patch_can_restore_automatic_resolution()
-> Result<(), oxiview_style::ThemeError> {
    let theme = Theme::from_toml(
        "version = 1\n[rules.grip]\ncursor = 'grab'\n[rules.grip.pressed]\ncursor = 'auto'",
    )?;
    let mut style = Style::default();
    let environment = ThemeEnvironment::default();
    theme
        .resolve("grip", Default::default(), environment)
        .apply_to(&mut style);
    assert_eq!(style.cursor, Some(PointerCursor::Grab));
    let pressed = InteractionState {
        pressed: true,
        ..Default::default()
    };
    theme
        .resolve("grip", pressed, environment)
        .apply_to(&mut style);
    assert_eq!(style.cursor, None);

    let mut patch = StylePatch {
        cursor: Some(Some(PointerCursor::Default)),
        ..Default::default()
    };
    patch.overlay(StylePatch::default());
    patch.apply_to(&mut style);
    assert_eq!(style.cursor, Some(PointerCursor::Default));
    patch.overlay(StylePatch {
        cursor: Some(None),
        ..Default::default()
    });
    patch.apply_to(&mut style);
    assert_eq!(style.cursor, None);
    Ok(())
}

#[test]
fn text_weight_accepts_only_open_type_integer_weights() {
    let theme = |value| {
        Theme::from_toml(&format!(
            "version = 1\n[rules.label]\ntext_weight = {value}"
        ))
    };
    for value in ["-1", "0", "1001", "600.0", "'600'", "true"] {
        assert_eq!(theme(value).unwrap_err().key(), "rules.label.text_weight");
    }
    for (value, expected) in [("1", 1), ("600", 600), ("1000", 1000)] {
        let weight = theme(value)
            .unwrap()
            .resolve(
                "label",
                InteractionState::default(),
                ThemeEnvironment::default(),
            )
            .text_weight;
        assert_eq!(weight, Some(expected));
    }
}

#[test]
fn linear_seeds_supply_both_palettes_and_allow_application_tokens()
-> Result<(), oxiview_style::ThemeError> {
    let source = r##"
        version = 1
        [tokens.colors]
        text_primary = "#18293A"
        accent = "#112233"
        custom = "#ABCDEF"
        [dark.colors]
        accent = "#445566"
        [high_contrast.colors]
        border_subtle = "#778899"
        [rules.panel]
        background = "@canvas"
        border_color = "@border_subtle"
        text_color = "@text_primary"
        [rules.panel.focused]
        focus_ring = { color = "@accent", width = 2, offset = -2 }
        [rules.label]
        text_color = "@custom"
    "##;
    let theme = Theme::from_linear_toml(source)?;
    assert_eq!(
        theme,
        Theme::from_toml(&source.replacen("version = 1", "version = 1\npalette = 'linear'", 1))?
    );
    let state = InteractionState {
        focused: true,
        ..InteractionState::default()
    };
    for dark in [false, true] {
        let environment = ThemeEnvironment {
            dark,
            ..Default::default()
        };
        let palette = LinearPalette::for_dark(dark);
        let (style, offset) = theme.resolve_with_focus_offset("panel", state, environment);
        assert_eq!(style.background, Some(palette.canvas));
        assert_eq!(style.border_color, Some(palette.border_subtle));
        assert_eq!(
            style.text_color,
            Some(Color::from_rgba8(0x18, 0x29, 0x3a, 255))
        );
        let [red, green, blue] = if dark {
            [0x44, 0x55, 0x66]
        } else {
            [0x11, 0x22, 0x33]
        };
        assert_eq!(
            style.focus_ring.map(|ring| ring.color),
            Some(Color::from_rgba8(red, green, blue, 255))
        );
        assert_eq!(offset, -2.0);
        assert_eq!(
            theme.resolve("label", state, environment).text_color,
            Some(Color::from_rgba8(0xab, 0xcd, 0xef, 255)),
        );
        let contrast = ThemeEnvironment {
            increased_contrast: true,
            ..environment
        };
        assert_eq!(
            theme.resolve("panel", state, contrast).border_color,
            Some(Color::from_rgba8(0x77, 0x88, 0x99, 255))
        );
    }
    let dark = LinearPalette::dark();
    assert_eq!(dark.canvas, Color::from_rgba8(8, 9, 11, 255));
    assert_eq!(dark.base, Color::from_rgba8(11, 12, 14, 255));
    assert_eq!(dark.elevated, Color::from_rgba8(16, 17, 20, 255));
    assert!(Theme::from_toml(source).is_err());
    Ok(())
}

#[test]
fn resolves_typed_palette_and_state_layers() -> Result<(), oxiview_style::ThemeError> {
    let theme = Theme::from_toml(
        r##"
        version = 1
        [tokens.colors]
        surface = "#eeeef0"
        system_accent = "#313257"
        [tokens.spacing]
        control_padding = 6
        ring_width = 2
        [tokens.radii]
        control_radius = 4.5
        [tokens.font_sizes]
        label = 15

        [dark.colors]
        surface = "#101122"
        [high_contrast.colors]
        system_accent = "#cdaa82ff"

        [rules.button]
        background = "@surface"
        padding = "@control_padding"
        border_radii = "@control_radius"
        text_size = "@label"
        [rules.button.hovered]
        background = "#808688"
        [rules.button.focused]
        background = "#101050"
        focus_ring = { color = "@system_accent", width = "@ring_width" }
        [rules.button.pressed]
        background = "#292990"
        [rules.button.disabled]
        background = "#888888"
    "##,
    )?;
    let idle = InteractionState::default();
    let light = theme.resolve("button", idle, ThemeEnvironment::default());
    assert_eq!(
        light.background,
        Some(Color::from_rgba8(0xee, 0xee, 0xf0, 255))
    );
    assert_eq!(light.padding, Some(Edges::all(Length::Points(6.0))));
    assert_eq!(light.border_radii, Some(CornerRadii::uniform(4.5)));
    assert_eq!(light.text_size, Some(15.0));
    assert!(light.focus_ring.is_none());

    let accent = Color::from_rgba8(20, 60, 81, 255);
    let environment = ThemeEnvironment {
        dark: true,
        accent_color: Some(accent),
        ..Default::default()
    };
    let dark = theme.resolve("button", idle, environment);
    assert_eq!(dark.background, Some(Color::from_rgba8(16, 17, 34, 255)));
    let mut combined = InteractionState {
        hovered: true,
        pressed: true,
        focused: true,
        disabled: false,
    };
    let pressed = theme.resolve("button", combined, environment);
    assert_eq!(
        pressed.background,
        Some(Color::from_rgba8(41, 41, 144, 255))
    );
    assert_eq!(
        pressed.focus_ring,
        Some(FocusRing {
            color: accent,
            width: 2.0
        })
    );

    combined.disabled = true;
    let contrast = theme.resolve(
        "button",
        combined,
        ThemeEnvironment {
            increased_contrast: true,
            ..environment
        },
    );
    assert_eq!(
        contrast.background,
        Some(Color::from_rgba8(136, 136, 136, 255))
    );
    assert_eq!(
        contrast.focus_ring.map(|ring| ring.color),
        Some(Color::from_rgba8(205, 170, 130, 255))
    );
    Ok(())
}

#[test]
fn state_rule_and_sparse_patch_can_each_clear_a_base_shadow()
-> Result<(), oxiview_style::ThemeError> {
    let theme = Theme::from_toml(
        r##"
        version = 1
        [rules.thumb]
        box_shadow = { color = "#1213160d", offset_y = 1, blur = 2 }
        [rules.thumb.disabled]
        box_shadow = "none"
        "##,
    )?;
    let idle = InteractionState::default();
    let environment = ThemeEnvironment::default();
    let mut style = Style::default();
    let shadow = BoxShadow {
        color: Color::from_rgba8(0x12, 0x13, 0x16, 0x0d),
        offset_x: 0.0,
        offset_y: 1.0,
        blur: 2.0,
        spread: 0.0,
        inset: false,
    };
    theme
        .resolve("thumb", idle, environment)
        .apply_to(&mut style);
    assert_eq!(style.box_shadow, [shadow]);
    let disabled = InteractionState {
        disabled: true,
        ..idle
    };
    theme
        .resolve("thumb", disabled, environment)
        .apply_to(&mut style);
    assert!(style.box_shadow.is_empty());

    let mut local = StylePatch {
        box_shadow: Some(vec![shadow]),
        ..Default::default()
    };
    local.overlay(StylePatch::default());
    local.apply_to(&mut style);
    assert_eq!(style.box_shadow, [shadow]);
    local.overlay(StylePatch {
        box_shadow: Some(vec![]),
        ..Default::default()
    });
    local.apply_to(&mut style);
    assert!(style.box_shadow.is_empty());

    for invalid in [
        BoxShadow {
            blur: -1.0,
            ..shadow
        },
        BoxShadow {
            spread: f64::INFINITY,
            ..shadow
        },
        BoxShadow {
            offset_y: f64::NAN,
            ..shadow
        },
    ] {
        local.box_shadow = Some(vec![shadow, invalid]);
        assert!(local.validate().is_err());
    }
    Ok(())
}

#[test]
fn border_width_rules_resolve_uniform_and_independent_logical_edges()
-> Result<(), oxiview_style::ThemeError> {
    let theme = Theme::from_toml(
        r#"
        version = 1
        [tokens.spacing]
        line = 0.5
        [dark.spacing]
        line = 1.5
        [rules.frame]
        border_width = "@line"
        [rules.frame.focused]
        border_width = { right = "@line", bottom = 2 }
        [rules.frame.disabled]
        border_width = 1
    "#,
    )?;
    let idle = InteractionState::default();
    let focused = InteractionState {
        focused: true,
        ..idle
    };
    let disabled = InteractionState {
        disabled: true,
        ..focused
    };
    for (dark, line) in [(false, 0.5), (true, 1.5)] {
        let environment = ThemeEnvironment {
            dark,
            ..Default::default()
        };
        let mut style = Style::default();
        theme
            .resolve("frame", idle, environment)
            .apply_to(&mut style);
        assert_eq!(style.layout.border_width, Edges::all(line));
        theme
            .resolve("frame", focused, environment)
            .apply_to(&mut style);
        assert_eq!(
            style.layout.border_width,
            Edges {
                left: 0.0,
                right: line,
                top: 0.0,
                bottom: 2.0
            }
        );
        theme
            .resolve("frame", disabled, environment)
            .apply_to(&mut style);
        assert_eq!(style.layout.border_width, Edges::all(1.0));
    }
    Ok(())
}

#[test]
fn validation_reports_the_offending_key_even_in_inactive_rules_and_palettes() {
    for (source, key) in [
        ("version = 2", "version"),
        ("version = 1\nmisspelling = true", "misspelling"),
        ("version = 1\npalette = 'unknown'", "palette"),
        (
            "version = 1\n[rules.panel]\nborder_width = -1",
            "rules.panel.border_width",
        ),
        (
            "version = 1\n[rules.panel]\nborder_width = 'auto'",
            "rules.panel.border_width",
        ),
        (
            "version = 1\n[rules.panel]\nborder_width = { left = nan }",
            "rules.panel.border_width.left",
        ),
        (
            "version = 1\n[rules.panel]\nborder_width = { top = -1 }",
            "rules.panel.border_width.top",
        ),
        (
            "version = 1\n[rules.panel]\nborder_width = { right = '@unknown' }",
            "rules.panel.border_width.right",
        ),
        (
            "version = 1\n[rules.panel]\nborder_width = { start = 1 }",
            "rules.panel.border_width.start",
        ),
        (
            "version = 1\n[tokens.spacing]\nsize = -1",
            "tokens.spacing.size",
        ),
        (
            "version = 1\n[tokens.radii]\nsize = nan",
            "tokens.radii.size",
        ),
        (
            "version = 1\n[tokens.font_sizes]\nsize = 0",
            "tokens.font_sizes.size",
        ),
        (
            "version = 1\n[tokens.colors]\nshade = '#aøbcd'",
            "tokens.colors.shade",
        ),
        (
            "version = 1\n[dark.colors]\nnew = '#000000'",
            "dark.colors.new",
        ),
        (
            "version = 1\n[rules.button]\npaddding = 0",
            "rules.button.paddding",
        ),
        (
            "version = 1\n[tokens.spacing]\nbody = 12\n[rules.button.disabled]\ntext_size = '@body'",
            "rules.button.disabled.text_size",
        ),
        (
            "version = 1\n[rules.button.focused]\nfocus_ring = { color = '#ffffff' }",
            "rules.button.focused.focus_ring.width",
        ),
        (
            "version = 1\n[rules.button.focused]\nfocus_ring = { color = '#ffffff', width = 2, offset = inf }",
            "rules.button.focused.focus_ring.offset",
        ),
        (
            "version = 1\n[rules.thumb.disabled]\nbox_shadow = { blur = 2 }",
            "rules.thumb.disabled.box_shadow.color",
        ),
        (
            "version = 1\n[rules.thumb]\nbox_shadow = { color = '@missing' }",
            "rules.thumb.box_shadow.color",
        ),
        (
            "version = 1\n[rules.thumb]\nbox_shadow = { color = '#1213160d', blur = -1 }",
            "rules.thumb.box_shadow.blur",
        ),
        (
            "version = 1\n[rules.thumb]\nbox_shadow = { color = '#1213160d', spread = nan }",
            "rules.thumb.box_shadow.spread",
        ),
    ] {
        assert_eq!(
            Theme::from_toml(source)
                .err()
                .as_ref()
                .map(|error| error.key()),
            Some(key),
            "{source}"
        );
    }
}

#[test]
fn shadow_stack_resolves_tokens_and_preserves_order_and_geometry_defaults()
-> Result<(), oxiview_style::ThemeError> {
    let theme = Theme::from_linear_toml(
        r##"
        version = 1
        [rules.control]
        box_shadow = [
          { color = "#00000073", offset_y = 1, blur = 2, inset = false },
          { color = "@text_muted", offset_y = 1, inset = true }
        ]
    "##,
    )?;
    for dark in [false, true] {
        let environment = ThemeEnvironment {
            dark,
            ..Default::default()
        };
        let style = theme.resolve("control", InteractionState::default(), environment);
        let outer = BoxShadow {
            offset_y: 1.0,
            blur: 2.0,
            ..BoxShadow::new(Color::from_rgba8(0, 0, 0, 0x73))
        };
        let inner = BoxShadow {
            inset: true,
            offset_y: 1.0,
            ..BoxShadow::new(LinearPalette::for_dark(dark).text_muted)
        };
        assert_eq!(style.box_shadow.as_deref(), Some([outer, inner].as_slice()));
    }
    for (layer, key) in [
        ("{ color = '#FFFFFF', inset = 'true' }", "inset"),
        ("{ color = '@unknown' }", "color"),
    ] {
        let source = format!(
            "version = 1\n[rules.control]\nbox_shadow = [{{ color = '#FFFFFF' }}, {layer}]"
        );
        assert_eq!(
            Theme::from_toml(&source).unwrap_err().key(),
            format!("rules.control.box_shadow[1].{key}")
        );
    }
    Ok(())
}
