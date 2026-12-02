//! Full-width window bars, status badges and numeric typography for the three Snake screens.

use super::{label, themed_layout};
use crate::{
    game::Phase,
    presentation::{Ui, blank, column, phase_caption, px, row},
};
use oxiview_base::{Color, CornerRadii};
use oxiview_core::{NodeSemantics, RichText, SemanticRole, TextSpan, TextSpanStyle, View};
use oxiview_core::{linear_text_style, node, text};
use oxiview_reactive::{Memo, ReactiveError};
use oxiview_style::{
    Alignment, Edges, LayoutStyle, Length, Style, StylePatch,
    linear::{LinearPalette, TypeRole},
};

fn horizontal(value: f64) -> Edges<Length> {
    Edges {
        left: px(value),
        right: px(value),
        ..Edges::all(px(0.))
    }
}

/// Lays out full-width bars around the inset board and sidebar.
pub fn window_layout() -> StylePatch {
    themed_layout(LayoutStyle {
        width: Length::Percent(1.),
        height: Length::Percent(1.),
        row_gap: px(10.),
        ..column()
    })
}

/// Gives the title bar a one-point divider at its bottom edge.
pub fn header_layout() -> StylePatch {
    themed_layout(LayoutStyle {
        height: px(48.),
        flex_shrink: 0.,
        padding: horizontal(14.),
        border_width: Edges {
            bottom: 1.,
            ..Edges::all(0.)
        },
        ..row()
    })
}

/// Insets the board and sidebar between the full-width bars.
pub fn play_area(min_height: f64) -> Style {
    blank(LayoutStyle {
        flex_grow: 1.,
        min_height: px(min_height),
        column_gap: px(12.),
        margin: horizontal(14.),
        align_items: Alignment::Stretch,
        ..row()
    })
}

/// Gives the shortcut bar a one-point divider at its top edge.
pub fn footer_layout() -> StylePatch {
    themed_layout(LayoutStyle {
        height: px(28.),
        flex_shrink: 0.,
        column_gap: px(12.),
        padding: horizontal(14.),
        border_width: Edges {
            top: 1.,
            ..Edges::all(0.)
        },
        ..row()
    })
}

/// Pairs the title with the current phase while leaving space for window actions.
pub fn heading(ui: &Ui) -> View {
    node()
        .style(blank(LayoutStyle {
            flex_grow: 1.,
            column_gap: px(10.),
            ..row()
        }))
        .child(label(ui, "Snake", TypeRole::HeadlineMd, "text"))
        .child(phase_badge(ui))
}

/// Displays a changing counter with large tabular digits.
pub fn score_number(value: Memo<u32>) -> View {
    let mut font = linear_text_style(TypeRole::HeadlineLg, Color::from_srgb([0.; 4]));
    font.tabular_nums = true;
    text("0", font)
        .theme_type("text")
        .style(blank(LayoutStyle::default()))
        .bind_text(move || Ok(value.get()?.to_string()))
}

struct StatusColors {
    fill: Color,
    border: Color,
    text: Color,
    dot: Color,
}

fn colors(phase: Phase, p: LinearPalette) -> StatusColors {
    let (fill, border, text, dot) = match phase {
        Phase::Ready => (p.container, p.border_subtle, p.text_secondary, p.text_muted),
        Phase::Paused => (
            p.warning_bg,
            p.warning_border,
            p.warning_text,
            p.warning_border,
        ),
        Phase::Running | Phase::Won => (
            p.diff_add_bg,
            p.diff_add_accent,
            p.diff_add_text,
            p.diff_add_accent,
        ),
        Phase::Over(_) => (p.error_bg, p.error, p.error, p.error),
    };
    StatusColors {
        fill,
        border,
        text,
        dot,
    }
}

/// Displays the current phase beside the game title in a semantic pill.
pub fn phase_badge(ui: &Ui) -> View {
    let phase = ui.phase;
    let palette = ui.palette;
    let status = move || Ok(colors(phase.get()?, palette.get()?));
    let dot = node().bind_style(move || {
        Ok(Style {
            background: status()?.dot,
            border_radii: CornerRadii::uniform(3.),
            ..blank(LayoutStyle {
                width: px(6.),
                height: px(6.),
                flex_shrink: 0.,
                ..row()
            })
        })
    });
    let caption = label(ui, "Ready", TypeRole::CaptionXs, "text").bind_rich_text(move || {
        let value = phase_caption(phase.get()?);
        RichText::new(
            value,
            vec![TextSpan {
                range: 0..value.len(),
                style: TextSpanStyle {
                    color: Some(status()?.text),
                    weight: Some(600),
                    ..Default::default()
                },
            }],
        )
        .map_err(|error| ReactiveError::User(error.to_string()))
    });
    node()
        .bind_style(move || {
            let colors = status()?;
            Ok(Style {
                background: colors.fill,
                border_color: colors.border,
                border_radii: CornerRadii::uniform(999.),
                ..blank(LayoutStyle {
                    height: px(22.),
                    column_gap: px(5.),
                    padding: horizontal(8.),
                    border_width: Edges::all(1.),
                    flex_shrink: 0.,
                    ..row()
                })
            })
        })
        .bind_semantics(move || {
            Ok(Some(NodeSemantics::new(
                SemanticRole::Status,
                phase_caption(phase.get()?),
            )))
        })
        .children([dot, caption])
}
