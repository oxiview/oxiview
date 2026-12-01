//! Linear Precision roles shared by the Rust and `.oxi` Snake screens.

use crate::{
    application::Action,
    game::Phase,
    presentation::{Ui, blank, button_enabled, column, draw_board, primary_caption, px, row},
};
use oxiview_base::{Color, CornerRadii};
use oxiview_core::{
    RichText, TextAlign, TextSpan, TextSpanStyle, View, linear_text_style, node, text,
};
use oxiview_reactive::ReactiveError;
use oxiview_style::{
    Alignment, ContentAlignment, Edges, LayoutStyle, Length, Position, Style, StylePatch,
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
    let state = ui.state;
    let notice = ui.notice;
    label(
        ui,
        "Press Enter or choose Start game.",
        TypeRole::BodySm,
        "muted",
    )
    .bind_text(move || {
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

/// Builds the face caption for either of the pointer-driven M4 screen sources.
pub fn button_label(ui: &Ui, action: Action, caption: &'static str, primary: bool) -> View {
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
            title.bind_text(move || Ok(primary_caption(phase.get()?).into()))
        }
        Action::Difficulty(_) | Action::Turn(_) => {
            let ui = ui.clone();
            title.bind_rich_text(move || {
                let caption = if let Action::Difficulty(choice) = action
                    && ui.difficulty.get()? == choice
                {
                    format!("✓ {caption}")
                } else {
                    caption.to_owned()
                };
                // The M4 pointer path changes appearance at the simulation boundary.
                // Keep caption paint in that update so it needs no animation frames.
                if caption.is_empty() || button_enabled(action, ui.phase.get()?) {
                    return Ok(RichText::plain(caption));
                }
                let color = ui.linear_palette()?.text_muted;
                let span = TextSpan {
                    range: 0..caption.len(),
                    style: TextSpanStyle {
                        color: Some(color),
                        ..Default::default()
                    },
                };
                RichText::new(caption, vec![span])
                    .map_err(|error| ReactiveError::User(error.to_string()))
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
        opacity: Some(225.0 / 255.0),
        border_radii: Some(CornerRadii::uniform(22.0)),
        z_index: Some(Some(-1)),
        ..themed_layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges::all(px(0.0)),
            border_width: M::BORDER_WIDTH,
            ..Default::default()
        })
    })
}

/// Marks a captured press while keeping the primary label on an opaque accent.
pub fn pressed_overlay_button(mut style: Style, palette: LinearPalette) -> Style {
    style.border_color = palette.border_strong;
    style
}

/// Score card geometry shared by all three Snake screens.
pub fn score_card() -> StylePatch {
    themed_layout(LayoutStyle {
        height: px(100.0),
        flex_grow: 1.0,
        flex_basis: px(0.0),
        padding: Edges::all(px(M::SPACE_4)),
        row_gap: px(M::SPACE_1),
        border_width: M::BORDER_WIDTH,
        ..column()
    })
}

/// Provides tonal status feedback while the badge caption names the phase.
pub fn phase_badge(phase: Phase, palette: LinearPalette) -> Style {
    Style {
        layout: LayoutStyle {
            width: px(124.0),
            height: px(M::COMPACT_ROW_MAX),
            justify_content: ContentAlignment::Center,
            align_items: Alignment::Center,
            flex_shrink: 0.0,
            border_width: M::BORDER_WIDTH,
            ..row()
        },
        background: match phase {
            Phase::Running | Phase::Won => palette.accent_container,
            Phase::Over(_) => palette.error_bg,
            _ => palette.container,
        },
        border_color: palette.border_subtle,
        border_radii: CornerRadii::uniform(M::RADIUS_SM),
        hit_test: false,
        ..Default::default()
    }
}
