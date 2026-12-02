//! Linear Precision roles shared by the Rust and `.oxi` Snake screens.

// Share the official keycap implementation with the pre-widgets milestone examples.
mod pace;
#[path = "../../../crates/oxiview-widgets/src/controls/glyph/keycap.rs"]
mod shared_keycap;
mod shell;
pub use pace::{pace_action_id, pace_track};
pub use shell::{
    footer_layout, header_layout, heading, phase_badge, play_area, score_number, window_layout,
};

use crate::{
    application::Action,
    game::Phase,
    presentation::{Ui, blank, column, draw_board, primary_caption, px, row},
};
use oxiview_base::{Color, CornerRadii};
use oxiview_core::{TextAlign, View, linear_text_style, node, text};
use oxiview_reactive::ReactiveError;
use oxiview_style::{
    Edges, LayoutStyle, Length, Position, Style, StylePatch,
    linear::{LinearMetrics as M, LinearPalette, TypeRole},
};

/// Creates a start-aligned native chrome label with a theme-owned foreground.
///
/// `ui` remains so existing screens can pass their handle. Shaping uses the tree-owned text system.
pub fn label(_ui: &Ui, source: impl Into<String>, role: TypeRole, theme: &str) -> View {
    chrome_text(source, role, theme, TextAlign::Start)
}

/// Creates a centered, full-width native chrome label.
///
/// `ui` remains so existing screens can pass their handle. Shaping uses the tree-owned text system.
pub fn centered_label(_ui: &Ui, source: impl Into<String>, role: TypeRole, theme: &str) -> View {
    chrome_text(source, role, theme, TextAlign::Center)
}

/// Binds the board's drawing to the game state and logical board size.
pub fn board_content(
    ui: &Ui,
) -> impl FnMut() -> Result<Vec<oxiview_scene::Primitive>, ReactiveError> + 'static {
    let game = ui.state;
    let board_size = ui.board_size;
    let counters = ui.counters.clone();
    move || {
        counters
            .board_updates
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(draw_board(&game.get()?, board_size.get()?))
    }
}

/// Binds the footer to the current notice, with the level and pace as its fallback.
pub fn game_notice(ui: &Ui) -> View {
    game_notice_with(ui, || Ok(None))
}

/// Lets the inline settings panel report changes in the same footer as game events.
pub fn game_notice_with(
    ui: &Ui,
    mut settings_notice: impl FnMut() -> Result<Option<String>, ReactiveError> + 'static,
) -> View {
    let state = ui.state;
    let notice = ui.notice;
    label(
        ui,
        "Press Enter or choose Start game.",
        TypeRole::CaptionXs,
        "muted",
    )
    .bind_text(move || {
        if let Some(message) = settings_notice()? {
            return Ok(message);
        }
        let game = state.get()?;
        let note = notice.get()?;
        Ok(if note.is_empty() {
            format!("Level {}  ·  {} pace", game.level, game.difficulty.name())
        } else {
            note
        })
    })
    .style(blank(LayoutStyle {
        flex_grow: 1.0,
        min_width: px(0.0),
        ..Default::default()
    }))
}

/// Shows the default bindings for the pointer-driven Snake screens.
pub fn default_shortcuts(ui: &Ui) -> View {
    shortcut_bar(ui, [keycap("Space"), keycap("Enter")])
}

/// Pairs the pause and new-game bindings with their action labels.
pub fn shortcut_bar(ui: &Ui, [pause, restart]: [View; 2]) -> View {
    let hint = |cap, action| {
        node()
            .style(blank(LayoutStyle {
                column_gap: px(M::SPACE_1),
                ..row()
            }))
            .child(cap)
            .child(label(ui, action, TypeRole::CaptionXs, "muted"))
    };
    node()
        .style(blank(LayoutStyle {
            flex_shrink: 0.0,
            column_gap: px(M::SPACE_3),
            ..row()
        }))
        .child(hint(pause, "Pause"))
        .child(hint(restart, "New game"))
}

/// Builds a passive Linear Precision keycap with vector shortcut symbols.
pub fn keycap(caption: &str) -> View {
    shared_keycap::keycap(caption)
}

/// Places only the keycap content inside an existing interactive direction-button face.
pub fn direction_symbol(caption: &str) -> View {
    shared_keycap::keycap_content(caption)
}

/// Resolves the window theme with the shared keycap and adaptive glyph rules.
///
/// # Errors
/// Returns a theme error when the window document or a control rule is invalid.
pub fn chrome_theme(document: &str) -> Result<oxiview_style::Theme, oxiview_style::ThemeError> {
    let keycap = include_str!("../../../crates/oxiview-widgets/src/controls/theme/keycap.toml");
    let glyph = include_str!("../../../crates/oxiview-widgets/src/controls/theme/glyph.toml");
    oxiview_style::Theme::from_toml(&format!("{document}\n{keycap}\n{glyph}"))
}

/// Builds the face caption for either of the pointer-driven M4 screen sources.
pub fn button_label(ui: &Ui, action: Action, caption: &'static str, primary: bool) -> View {
    if matches!(action, Action::Turn(_)) {
        return direction_symbol(caption);
    }
    let title = label(
        ui,
        caption,
        TypeRole::LabelLg,
        if primary {
            "primary_label"
        } else {
            "button_label"
        },
    );
    match action {
        Action::Primary => {
            let phase = ui.phase;
            title.bind_text(move || {
                let phase = phase.get()?;
                Ok(if primary && phase == Phase::Paused {
                    "Resume game"
                } else {
                    primary_caption(phase)
                }
                .into())
            })
        }
        _ => title,
    }
}

fn chrome_text(source: impl Into<String>, role: TypeRole, theme: &str, align: TextAlign) -> View {
    let mut style = linear_text_style(role, Color::from_srgb([0.0; 4]));
    style.align = align;
    text(source, style)
        .style(blank(LayoutStyle {
            width: if align == TextAlign::Center {
                Length::Percent(1.0)
            } else {
                Length::Auto
            },
            flex_shrink: 0.0,
            min_width: px(0.0),
            ..Default::default()
        }))
        .theme_type(theme)
}

/// Keeps the authored layout and delegates painting to the theme.
pub fn themed_layout(layout: LayoutStyle) -> StylePatch {
    StylePatch {
        layout: layout.into(),
        hit_test: Some(false),
        ..Default::default()
    }
}

/// Paints the full-board menu beneath its text and controls.
pub fn overlay_backdrop() -> View {
    node().theme_type("game_menu").style_patch(StylePatch {
        border_radii: Some(CornerRadii::uniform(10.0)),
        z_index: Some(Some(-1)),
        ..themed_layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges::all(px(0.0)),
            border_width: Edges::all(M::BORDER_WIDTH),
            ..Default::default()
        })
    })
}

/// Marks a captured press while keeping the primary label on an opaque accent.
pub fn pressed_overlay_button(mut style: Style, palette: LinearPalette) -> Style {
    style.box_shadow.clear();
    style.background = palette.accent_pressed;
    style.border_color = palette.border_strong;
    style
}

/// Score card geometry shared by all three Snake screens.
pub fn score_card() -> StylePatch {
    themed_layout(LayoutStyle {
        height: px(68.0),
        flex_grow: 1.0,
        flex_basis: px(0.0),
        padding: Edges::all(px(10.)),
        row_gap: px(M::SPACE_1),
        border_width: Edges::all(M::BORDER_WIDTH),
        ..column()
    })
}
