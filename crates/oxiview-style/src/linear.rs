//! Semantic design tokens for Linear Precision desktop controls.

use oxiview_base::Color;
use std::{sync::LazyLock, time::Duration};

macro_rules! palette {
    ($($role:ident: $light:literal, $dark:literal;)+) => {
        /// Owned semantic colors for one Linear Precision appearance.
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct LinearPalette {
            $(#[doc = concat!("Linear Precision `", stringify!($role), "` color.")]
            pub $role: Color,)+
        }

        impl LinearPalette {
            /// Returns the light palette.
            pub fn light() -> Self {
                static LIGHT: LazyLock<LinearPalette> =
                    LazyLock::new(|| LinearPalette { $($role: rgb($light),)+ });
                *LIGHT
            }

            /// Returns the dark palette.
            pub fn dark() -> Self {
                static DARK: LazyLock<LinearPalette> =
                    LazyLock::new(|| LinearPalette { $($role: rgb($dark),)+ });
                *DARK
            }

            /// Selects the palette for the effective appearance.
            pub fn for_dark(dark: bool) -> Self {
                if dark { Self::dark() } else { Self::light() }
            }

            pub(crate) fn tokens(self) -> [(&'static str, Color); palette!(@count $($role)+)] {
                [$((stringify!($role), self.$role),)+]
            }
        }
    };
    (@count $($role:ident)+) => { [$(stringify!($role)),+].len() };
}

palette! {
    canvas:          0xF1F2F6, 0x08090B;
    base:            0xF7F8FA, 0x0B0C0E;
    elevated:        0xFFFFFF, 0x101114;
    container:       0xE8EAF0, 0x191C22;
    container_high:  0xDFE1E8, 0x22252E;
    border_subtle:   0xD9DCE5, 0x272A34;
    border_strong:   0x8B90A0, 0x5F6575;
    text_primary:    0x121316, 0xF2F3F5;
    text_secondary:  0x575B69, 0x9BA1AE;
    text_muted:      0x8B90A0, 0x5F6575;
    accent:          0x5E6AD2, 0x5E6AD2;
    accent_hover:    0x4B56C0, 0x717CE0;
    on_accent:       0xFFFFFF, 0xFFFFFF;
    accent_container: 0xE5E7F0, 0x262B47;
    focus_ring:      0x5E6AD2, 0x5E6AD2;
    error:           0xDC2626, 0xF87171;
    error_bg:        0xFEE2E2, 0x3B1519;
    warning_border:  0xD97706, 0xF59E0B;
    warning_bg:      0xFEF7E6, 0x231B0E;
    warning_text:    0x78350F, 0xFDE68A;
    diff_add_bg:     0xECFDF3, 0x0D231A;
    diff_add_accent: 0x16A34A, 0x22C55E;
    diff_add_text:   0x14532D, 0x86EFAC;
    diff_del_bg:     0xFEF2F2, 0x261216;
    diff_del_accent: 0xDC2626, 0xEF4444;
    diff_del_text:   0x7F1D1D, 0xFCA5A5;
}

fn rgb(hex: u32) -> Color {
    let [_, red, green, blue] = hex.to_be_bytes();
    Color::from_rgba8(red, green, blue, 255)
}

/// Official ordered family stack for interface text.
pub const SANS_STACK: &str = r#""Inter", -apple-system, BlinkMacSystemFont, "PingFang SC", "Noto Sans SC", "Microsoft YaHei", "Hiragino Sans GB", sans-serif"#;

/// Official ordered family stack for code and tabular figures.
pub const MONO_STACK: &str =
    r#""JetBrains Mono", "SF Mono", "Cascadia Code", "PingFang SC", "Noto Sans SC", monospace"#;

/// Semantic roles on the Linear Precision type scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeRole {
    /// Standalone overview title.
    DisplayLg,
    /// Page title.
    HeadlineLg,
    /// Dialog or section title.
    HeadlineMd,
    /// Panel or context-bar title.
    TitleSm,
    /// Standard prose and input text.
    BodyMd,
    /// Supporting text and table cells.
    BodySm,
    /// Buttons and menu items.
    LabelLg,
    /// Group labels, badges, and table headers.
    LabelSm,
    /// Code and terminal output.
    CodeMd,
    /// Line numbers, shortcuts, and tabular figures.
    CodeSm,
}

/// Typography for one role, measured in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeMetrics {
    /// Logical font size.
    pub size: f64,
    /// Logical line height.
    pub line_height: f64,
    /// OpenType weight.
    pub weight: u16,
    /// Logical spacing between letters.
    pub tracking: f64,
    /// Preferred families in fallback order.
    pub font_stack: &'static str,
    /// Whether to request tabular figures.
    pub tabular_nums: bool,
}

impl TypeRole {
    /// Returns the official metrics for this role.
    pub const fn metrics(self) -> TypeMetrics {
        let (size, line_height, weight, tracking) = match self {
            Self::DisplayLg => (34.0, 42.0, 600, -0.5),
            Self::HeadlineLg => (20.0, 28.0, 600, -0.3),
            Self::HeadlineMd => (16.0, 24.0, 600, -0.2),
            Self::TitleSm => (13.0, 18.0, 600, -0.1),
            Self::BodyMd => (13.0, 20.0, 400, 0.0),
            Self::BodySm => (12.0, 18.0, 400, 0.0),
            Self::LabelLg => (13.0, 18.0, 500, 0.0),
            Self::LabelSm => (12.0, 16.0, 500, 0.1),
            Self::CodeMd => (12.0, 20.0, 400, 0.0),
            Self::CodeSm => (12.0, 16.0, 500, 0.0),
        };
        let tabular_nums = matches!(self, Self::CodeMd | Self::CodeSm);
        TypeMetrics {
            size,
            line_height,
            weight,
            tracking,
            font_stack: if tabular_nums { MONO_STACK } else { SANS_STACK },
            tabular_nums,
        }
    }
}

/// Shared Linear Precision dimensions in logical pixels, layer levels, and timing.
pub struct LinearMetrics;

impl LinearMetrics {
    /// 4-pixel spacing step.
    pub const SPACE_1: f64 = 4.0;
    /// 8-pixel spacing step.
    pub const SPACE_2: f64 = 8.0;
    /// 12-pixel spacing step.
    pub const SPACE_3: f64 = 12.0;
    /// 16-pixel spacing step.
    pub const SPACE_4: f64 = 16.0;
    /// 20-pixel spacing step.
    pub const SPACE_5: f64 = 20.0;
    /// 24-pixel spacing step.
    pub const SPACE_6: f64 = 24.0;
    /// 28-pixel spacing step.
    pub const SPACE_7: f64 = 28.0;
    /// 32-pixel spacing step.
    pub const SPACE_8: f64 = 32.0;

    /// Radius for keycaps, checkboxes, and inline badges.
    pub const RADIUS_SM: f64 = 4.0;
    /// Radius for buttons, inputs, and list rows.
    pub const RADIUS_BASE: f64 = 6.0;
    /// Radius for panels, cards, and menus.
    pub const RADIUS_MD: f64 = 8.0;
    /// Radius for modal dialogs.
    pub const RADIUS_LG: f64 = 10.0;

    /// Minimum compact row height.
    pub const COMPACT_ROW_MIN: f64 = 28.0;
    /// Maximum compact row height.
    pub const COMPACT_ROW_MAX: f64 = 32.0;
    /// Minimum vertical compact padding.
    pub const COMPACT_PADDING_MIN: f64 = 4.0;
    /// Maximum vertical compact padding.
    pub const COMPACT_PADDING_MAX: f64 = 6.0;
    /// Minimum comfortable control height.
    pub const COMFORTABLE_CONTROL_MIN: f64 = 32.0;
    /// Maximum comfortable control height.
    pub const COMFORTABLE_CONTROL_MAX: f64 = 36.0;
    /// Minimum interior padding for comfortable cards.
    pub const COMFORTABLE_PADDING_MIN: f64 = 16.0;
    /// Maximum interior padding for comfortable cards.
    pub const COMFORTABLE_PADDING_MAX: f64 = 24.0;

    /// Standard border width.
    pub const BORDER_WIDTH: f64 = 1.0;
    /// Keyboard focus ring width.
    pub const FOCUS_WIDTH: f64 = 2.0;
    /// Signed focus ring offset for inline items.
    pub const FOCUS_INSET: f64 = -2.0;
    /// Focus ring gap outside stand-alone controls.
    pub const FOCUS_OUTSET: f64 = 2.0;
    /// Width of the selection indicator.
    pub const SELECTION_INDICATOR_WIDTH: f64 = 2.0;
    /// Thickness of the IME composition underline.
    pub const IME_UNDERLINE_WIDTH: f64 = 2.0;
    /// Group opacity of a disabled control.
    pub const DISABLED_OPACITY: f64 = 0.48;

    /// Linear icon stroke width.
    pub const ICON_STROKE: f64 = 1.5;
    /// Icon size for buttons and table controls.
    pub const ICON_SM: f64 = 14.0;
    /// Icon size for input prefixes, menus, and navigation.
    pub const ICON_MD: f64 = 16.0;
    /// Icon size for dialogs and empty states.
    pub const ICON_LG: f64 = 20.0;

    /// Stacking level for ordinary content.
    pub const Z_BASE: i32 = 0;
    /// Stacking level for sticky headers.
    pub const Z_STICKY: i32 = 10;
    /// Stacking level for transient overlays.
    pub const Z_OVERLAY: i32 = 100;
    /// Stacking level for modal surfaces.
    pub const Z_MODAL: i32 = 200;
    /// Stacking level for toast notifications.
    pub const Z_TOAST: i32 = 300;

    /// Duration of an interactive state change.
    pub const STATE_CHANGE: Duration = Duration::from_millis(80);
    /// Duration of an entering transient surface.
    pub const SURFACE_ENTER: Duration = Duration::from_millis(150);
    /// Duration of an exiting transient surface.
    pub const SURFACE_EXIT: Duration = Duration::from_millis(110);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{InteractionState, Theme, ThemeEnvironment};
    use std::collections::BTreeMap;

    #[test]
    fn palette_tokens_match_the_design_table() {
        let design = include_str!("../../../docs/conventions/ui-design.md");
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
        assert_eq!(expected.len(), 26);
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
}
