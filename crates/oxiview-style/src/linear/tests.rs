use super::*;
use crate::{InteractionState, Theme, ThemeEnvironment};
use std::collections::BTreeMap;

#[test]
fn palette_tokens_match_the_design_table() {
    let design = include_str!("../../../../docs/conventions/ui-design.md");
    let mut lines = design.lines();
    let header = lines.find_map(|line| {
        let cells = table_cells(line)?;
        let [role, light, dark, ..] = cells.as_slice() else {
            return None;
        };
        (matches!(*role, "Role" | "Native role") && *light == "Light" && *dark == "Dark")
            .then_some(cells)
    });
    assert!(header.is_some(), "missing Linear Precision palette table");

    let mut documented = BTreeMap::new();
    for cells in lines.skip(1).map_while(table_cells) {
        let [role, light, dark, ..] = cells.as_slice() else {
            panic!("incomplete palette row: {cells:?}");
        };
        assert!(
            documented
                .insert(*role, (hex_color(light), hex_color(dark)))
                .is_none(),
            "duplicate palette role {role}"
        );
    }

    let expected = LinearPalette::light()
        .tokens()
        .into_iter()
        .zip(LinearPalette::dark().tokens())
        .map(|((role, light), (_, dark))| (role, (light, dark)))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(expected.len(), 27);
    assert_eq!(documented, expected);
}

fn table_cells(line: &str) -> Option<Vec<&str>> {
    Some(
        line.trim()
            .strip_prefix('|')?
            .strip_suffix('|')?
            .split('|')
            .map(|cell| cell.trim().trim_matches('`'))
            .collect(),
    )
}

#[test]
fn compact_text_roles_use_sans_metrics_and_tabular_figures_for_numbers() {
    let caption = TypeRole::CaptionXs.metrics();
    assert_eq!(caption.font_stack, SANS_STACK);
    assert_eq!(
        (
            caption.size,
            caption.line_height,
            caption.weight,
            caption.tracking
        ),
        (11.0, 16.0, 500, 0.15)
    );
    assert!(!caption.tabular_nums);
    let numbers = TypeRole::TabularSm.metrics();
    assert_eq!(numbers.font_stack, SANS_STACK);
    assert_eq!(
        (
            numbers.size,
            numbers.line_height,
            numbers.weight,
            numbers.tracking
        ),
        (12.0, 16.0, 500, 0.0)
    );
    assert!(numbers.tabular_nums);
}

fn hex_color(cell: &str) -> Color {
    let digits = cell.strip_prefix('#').expect("palette color begins with #");
    assert_eq!(digits.len(), 6, "expected an RGB hex color: {cell}");
    rgb(u32::from_str_radix(digits, 16).expect("valid RGB hex digits"))
}

#[test]
fn workspace_surfaces_and_primary_action_labels_meet_contrast_targets()
-> Result<(), crate::ThemeError> {
    let theme = Theme::from_linear_toml(
        "version = 1\n[rules.primary]\nbackground = '@accent'\ntext_color = '@on_accent'\n[rules.primary.hovered]\nbackground = '@accent_readable_hover'",
    )?;
    for dark in [false, true] {
        let palette = LinearPalette::for_dark(dark);
        assert!(contrast(palette.on_accent, palette.accent_pressed) > 4.5);
        for (role, surface) in [
            ("canvas", palette.canvas),
            ("base", palette.base),
            ("elevated", palette.elevated),
            ("container", palette.container),
            ("container_high", palette.container_high),
            ("accent_container", palette.accent_container),
        ] {
            for (foreground, minimum) in
                [(palette.text_primary, 12.0), (palette.text_secondary, 4.5)]
            {
                let ratio = contrast(foreground, surface);
                assert!(
                    ratio >= minimum,
                    "{role} (dark={dark}) has {ratio:.2}:1 contrast, expected {minimum}:1"
                );
            }
        }

        for hovered in [false, true] {
            let style = theme.resolve(
                "primary",
                InteractionState {
                    hovered,
                    ..InteractionState::default()
                },
                ThemeEnvironment {
                    dark,
                    ..ThemeEnvironment::default()
                },
            );
            let fill = if hovered && !dark {
                palette.accent_hover
            } else {
                palette.accent
            };
            assert_eq!(style.background, Some(fill));
            assert_eq!(style.text_color, Some(palette.on_accent));
            let ratio = contrast(palette.on_accent, fill);
            assert!(
                ratio >= 4.5,
                "primary action (dark={dark}, hovered={hovered}) has {ratio:.2}:1 contrast"
            );
        }
    }
    Ok(())
}

fn contrast(foreground: Color, background: Color) -> f64 {
    let luminance = |color: Color| {
        let [red, green, blue, alpha] = color.to_linear().map(f64::from);
        assert_eq!(alpha, 1.0);
        0.2126 * red + 0.7152 * green + 0.0722 * blue
    };
    let a = luminance(foreground);
    let b = luminance(background);
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
