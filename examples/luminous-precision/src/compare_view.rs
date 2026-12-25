//! View ③: Interactive Before / After Split Curtain Comparison (Linear vs Luminous Precision).

use crate::app::{StudioState, reactive_col};
use oxiview::input::{NodeSemantics, SemanticRole};
use oxiview::luminous::{
    ButtonVariant, CometBorderTrail, CometMode, CometTrailOptions, LuminousAppearance,
    LuminousButton, LuminousKeycap, LuminousPalette, LuminousScrollArea, LuminousTypeRole,
    ProximityRimCard, StatusCapsule, StatusTone, luminous_text_style,
};
use oxiview::style::{
    Alignment, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Overflow, Style,
};
use oxiview::{Color, CornerRadii, Slider, UiError, View, node, text};

/// Renders View ③ with an interactive `5%..95%` split-curtain slider and cyan divider.
pub(crate) fn view(state: &StudioState, palette: LuminousPalette) -> Result<View, UiError> {
    let ratio_signal = state.split_ratio;
    let controls = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                justify_content: ContentAlignment::SpaceBetween,
                width: Length::Percent(1.0),
                column_gap: Length::Points(16.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            "Before / After Split Comparison · Linear Precision vs Luminous Precision",
            luminous_text_style(LuminousTypeRole::SectionTitle, palette.text_primary),
        ))
        .child(
            node()
                .style(Style {
                    layout: LayoutStyle {
                        width: Length::Points(280.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Length::Points(4.0),
                        ..LayoutStyle::default()
                    },
                    ..Style::default()
                })
                .child(text(
                    "SPLIT CURTAIN (5% – 95%)",
                    luminous_text_style(LuminousTypeRole::MonoMeta, palette.text_secondary),
                ))
                .child(
                    Slider::new(ratio_signal, 5.0..=95.0)
                        .step(1.0)
                        .label("Before After Split Curtain")
                        .view(),
                ),
        );

    let stage = reactive_col(
        false,
        move || Ok(ratio_signal.get()?.clamp(5.0, 95.0).round() as i32),
        move |ratio| split_stage(palette, f64::from(ratio)),
    );

    let stack = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                padding: Edges {
                    left: Length::Points(24.0),
                    right: Length::Points(24.0),
                    top: Length::Points(20.0),
                    bottom: Length::Points(96.0),
                },
                row_gap: Length::Points(18.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(controls)
        .child(stage);

    Ok(node()
        .semantics(NodeSemantics::new(
            SemanticRole::Region,
            "Before and after comparison",
        ))
        .style(Style {
            layout: LayoutStyle {
                flex_grow: 1.0,
                width: Length::Percent(1.0),
                height: Length::Percent(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(LuminousScrollArea::new(palette).vertical("Compare scroll", stack)))
}

fn split_stage(palette: LuminousPalette, ratio: f64) -> Result<View, UiError> {
    let left_pct = ratio / 100.0;
    let right_pct = (100.0 - ratio) / 100.0;

    let left_pane = node()
        .style(Style {
            overflow: Overflow::Clip,
            layout: LayoutStyle {
                width: Length::Percent(left_pct),
                min_height: Length::Points(540.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(linear_baseline_panel(palette.appearance));

    let divider = node()
        .semantics(NodeSemantics::new(
            SemanticRole::Generic,
            "Split curtain divider",
        ))
        .style(Style {
            background: palette.cyan,
            layout: LayoutStyle {
                width: Length::Points(2.0),
                min_height: Length::Points(540.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        });

    let right_pane = node()
        .style(Style {
            overflow: Overflow::Clip,
            layout: LayoutStyle {
                width: Length::Percent(right_pct),
                min_height: Length::Points(540.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(luminous_optical_panel(palette));

    Ok(node()
        .style(Style {
            border_color: palette.border_strong,
            border_radii: CornerRadii::uniform(16.0),
            overflow: Overflow::Clip,
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Stretch,
                width: Length::Percent(1.0),
                border_width: Edges::all(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(left_pane)
        .child(divider)
        .child(right_pane))
}

fn linear_baseline_panel(appearance: LuminousAppearance) -> View {
    let (bg, card_bg, border, text_hi, text_lo, accent) = match appearance {
        LuminousAppearance::ObsidianDark => (
            Color::from_rgba8(0x16, 0x17, 0x1A, 255),
            Color::from_rgba8(0x1E, 0x20, 0x25, 255),
            Color::from_rgba8(0x32, 0x35, 0x3E, 255),
            Color::from_rgba8(0xEC, 0xEE, 0xF2, 255),
            Color::from_rgba8(0x9A, 0xA0, 0xAE, 255),
            Color::from_rgba8(0x4F, 0x6B, 0xED, 255),
        ),
        LuminousAppearance::PorcelainLight => (
            Color::from_rgba8(0xF5, 0xF6, 0xF8, 255),
            Color::from_rgba8(0xFF, 0xFF, 0xFF, 255),
            Color::from_rgba8(0xDC, 0xE0, 0xE8, 255),
            Color::from_rgba8(0x1A, 0x1D, 0x24, 255),
            Color::from_rgba8(0x5E, 0x66, 0x76, 255),
            Color::from_rgba8(0x3B, 0x56, 0xD9, 255),
        ),
    };

    let flat_card = node()
        .style(Style {
            background: card_bg,
            border_color: border,
            border_radii: CornerRadii::uniform(8.0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                padding: Edges::all(Length::Points(16.0)),
                row_gap: Length::Points(10.0),
                border_width: Edges::all(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            "Command Row · Flat Fill Selection",
            luminous_text_style(LuminousTypeRole::CardTitle, text_hi),
        ))
        .child(
            node()
                .style(Style {
                    background: accent,
                    border_radii: CornerRadii::uniform(6.0),
                    layout: LayoutStyle {
                        width: Length::Percent(1.0),
                        padding: Edges::symmetric(Length::Points(12.0), Length::Points(9.0)),
                        ..LayoutStyle::default()
                    },
                    ..Style::default()
                })
                .child(text(
                    "Compile Frame Pipeline",
                    luminous_text_style(
                        LuminousTypeRole::Body,
                        Color::from_rgba8(255, 255, 255, 255),
                    ),
                )),
        )
        .child(text(
            "Flat hairline cards, static focus outline, no radial specular rim or comet arc.",
            luminous_text_style(LuminousTypeRole::Body, text_lo),
        ));

    node()
        .style(Style {
            background: bg,
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                height: Length::Percent(1.0),
                padding: Edges::all(Length::Points(24.0)),
                row_gap: Length::Points(16.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            "BEFORE · LINEAR PRECISION BASELINE",
            luminous_text_style(LuminousTypeRole::MonoMeta, text_lo),
        ))
        .child(text(
            "Default House Style",
            luminous_text_style(LuminousTypeRole::SectionTitle, text_hi),
        ))
        .child(flat_card)
}

fn luminous_optical_panel(palette: LuminousPalette) -> View {
    let comet_row = CometBorderTrail::new(
        palette,
        node()
            .style(Style {
                layout: LayoutStyle {
                    flex_direction: FlexDirection::Row,
                    align_items: Alignment::Center,
                    justify_content: ContentAlignment::SpaceBetween,
                    width: Length::Percent(1.0),
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .child(text(
                "Compile Frame Pipeline",
                luminous_text_style(LuminousTypeRole::Body, palette.text_primary),
            ))
            .child(LuminousKeycap::new(palette, "⌘K").view()),
    )
    .options(CometTrailOptions::default().mode(CometMode::OneShot))
    .padding(12.0)
    .view();

    let optical_card = ProximityRimCard::new(
        palette,
        node()
            .style(Style {
                layout: LayoutStyle {
                    flex_direction: FlexDirection::Column,
                    width: Length::Percent(1.0),
                    row_gap: Length::Points(12.0),
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .child(text(
                "Command Row · Obsidian Core + Incandescent Comet",
                luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
            ))
            .child(comet_row)
            .child(
                node()
                    .style(Style {
                        layout: LayoutStyle {
                            flex_direction: FlexDirection::Row,
                            align_items: Alignment::Center,
                            column_gap: Length::Points(10.0),
                            ..LayoutStyle::default()
                        },
                        ..Style::default()
                    })
                    .child(
                        LuminousButton::new(palette, "⚡ Commit Frame")
                            .variant(ButtonVariant::Primary)
                            .view(),
                    )
                    .child(
                        StatusCapsule::new(palette, "12:1 CONTRAST FLOOR")
                            .tone(StatusTone::Verified)
                            .pulsing(false)
                            .view(),
                    ),
            ),
    )
    .view();

    node()
        .style(Style {
            background: palette.base,
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                height: Length::Percent(1.0),
                padding: Edges::all(Length::Points(24.0)),
                row_gap: Length::Points(16.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            "AFTER · LUMINOUS PRECISION OPTICAL",
            luminous_text_style(LuminousTypeRole::MonoMeta, palette.cyan),
        ))
        .child(text(
            "Opt-In Optical Pack",
            luminous_text_style(LuminousTypeRole::SectionTitle, palette.text_primary),
        ))
        .child(optical_card)
}
