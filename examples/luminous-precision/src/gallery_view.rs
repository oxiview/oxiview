//! View ②: Self-drawn 3-Screen Native Desktop Workbench Gallery.

use crate::app::{StudioState, reactive_col, to_ui_err};
use oxiview::input::{NodeSemantics, SemanticRole};
use oxiview::luminous::{
    ButtonVariant, CometBorderTrail, CometMode, CometTrailOptions, DualSpeedSegmented,
    LuminousButton, LuminousKeycap, LuminousPalette, LuminousScrollArea, LuminousSegmentOption,
    LuminousTelemetryChart, LuminousTypeRole, ProximityRimCard, RangeScrubber, SignalPulseDag,
    SquishSwitch, StatusCapsule, StatusTone, luminous_text_style,
};
use oxiview::style::{
    Alignment, ContentAlignment, Edges, FlexDirection, FlexWrap, LayoutStyle, Length, Overflow,
    Style,
};
use oxiview::{CornerRadii, UiError, View, node, signal, text};

/// Renders View ② with a 3-screen `DualSpeedSegmented` selector.
pub(crate) fn view(state: &StudioState, palette: LuminousPalette) -> Result<View, UiError> {
    let switcher = DualSpeedSegmented::new(
        palette,
        "Gallery screen selector",
        state.gallery_screen,
        vec![
            LuminousSegmentOption::new("showcase", "1 · Showcase Stage"),
            LuminousSegmentOption::new("workbench", "2 · 100k Telemetry & Graph Workbench"),
            LuminousSegmentOption::new("matrix", "3 · Optical Glass ⌘K & Tactile Control Matrix"),
        ],
    )
    .map_err(to_ui_err)?
    .view();

    let header = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                justify_content: ContentAlignment::SpaceBetween,
                width: Length::Percent(1.0),
                column_gap: Length::Points(12.0),
                flex_wrap: FlexWrap::Wrap,
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            "3-Screen Native Desktop Workbench Gallery",
            luminous_text_style(LuminousTypeRole::SectionTitle, palette.text_primary),
        ))
        .child(switcher);

    let screen_signal = state.gallery_screen;
    let body_state = state.clone();
    let content = reactive_col(
        false,
        move || screen_signal.get(),
        move |screen| match screen {
            1 => telemetry_workbench_screen(&body_state, palette),
            2 => control_matrix_screen(palette),
            _ => showcase_stage_screen(&body_state, palette),
        },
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
        .child(header)
        .child(content);

    Ok(node()
        .semantics(NodeSemantics::new(
            SemanticRole::Region,
            "3-Screen desktop gallery",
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
        .child(LuminousScrollArea::new(palette).vertical("Gallery scroll", stack)))
}

fn showcase_stage_screen(state: &StudioState, palette: LuminousPalette) -> Result<View, UiError> {
    let live = state.live_stream.get().unwrap_or(true);
    let comet_card = CometBorderTrail::new(
        palette,
        node()
            .style(Style {
                layout: LayoutStyle {
                    flex_direction: FlexDirection::Column,
                    row_gap: Length::Points(8.0),
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .child(
                StatusCapsule::new(palette, "SCREEN 1 · SHOWCASE STAGE")
                    .tone(StatusTone::Telemetry)
                    .pulsing(live)
                    .view(),
            )
            .child(text(
                "Constant-Arc-Length Comet Spotlight & OKLCH Depth",
                luminous_text_style(LuminousTypeRole::SectionTitle, palette.text_primary),
            ))
            .child(text(
                "Zero-WebView native Rust composition rendered at 120 Hz on wgpu and vello_cpu.",
                luminous_text_style(LuminousTypeRole::Body, palette.text_secondary),
            )),
    )
    .options(CometTrailOptions::default().mode(if live {
        CometMode::SingleComet
    } else {
        CometMode::OneShot
    }))
    .padding(20.0)
    .view();

    let kpi = |label: &str, value: &str, tone: StatusTone| {
        ProximityRimCard::new(
            palette,
            node()
                .style(Style {
                    layout: LayoutStyle {
                        flex_direction: FlexDirection::Column,
                        row_gap: Length::Points(6.0),
                        ..LayoutStyle::default()
                    },
                    ..Style::default()
                })
                .child(text(
                    label,
                    luminous_text_style(LuminousTypeRole::MonoMeta, palette.text_muted),
                ))
                .child(text(
                    value,
                    luminous_text_style(LuminousTypeRole::OdometerDigit, palette.text_primary),
                ))
                .child(
                    StatusCapsule::new(palette, "VERIFIED")
                        .tone(tone)
                        .pulsing(false)
                        .view(),
                ),
        )
        .view()
    };

    let row = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                column_gap: Length::Points(16.0),
                width: Length::Percent(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(kpi("FRAME BUDGET", "8.33 ms", StatusTone::Verified))
        .child(kpi("SPRING SOLVER", "240 Hz", StatusTone::Telemetry))
        .child(kpi("IDLE DEMAND", "0.0 FPS", StatusTone::Verified));

    Ok(node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                row_gap: Length::Points(16.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(comet_card)
        .child(row))
}

fn workbench_sidebar(palette: LuminousPalette) -> View {
    let rail_item = |label: &str, active: bool| {
        node()
            .style(Style {
                background: if active {
                    palette.obsidian_core
                } else {
                    palette.plate
                },
                border_color: if active {
                    palette.cyan
                } else {
                    palette.border_hairline
                },
                border_radii: CornerRadii::uniform(8.0),
                layout: LayoutStyle {
                    width: Length::Percent(1.0),
                    padding: Edges::symmetric(Length::Points(12.0), Length::Points(8.0)),
                    border_width: Edges::all(1.0),
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .child(text(
                label,
                luminous_text_style(
                    LuminousTypeRole::ControlLabel,
                    if active {
                        palette.text_primary
                    } else {
                        palette.text_secondary
                    },
                ),
            ))
    };

    node()
        .semantics(NodeSemantics::new(
            SemanticRole::Region,
            "Workbench optical sidebar rail",
        ))
        .style(Style {
            background: palette.base,
            border_color: palette.border_strong,
            border_radii: CornerRadii::uniform(14.0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Points(240.0),
                padding: Edges::all(Length::Points(14.0)),
                row_gap: Length::Points(8.0),
                border_width: Edges::all(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            "OPTICAL WORKBENCH",
            luminous_text_style(LuminousTypeRole::MonoMeta, palette.text_muted),
        ))
        .child(rail_item("● 100k Frame Telemetry", true))
        .child(rail_item("○ Signal Pulse DAG", false))
        .child(rail_item("○ Render Pass Profiler", false))
        .child(rail_item("○ GPU Texture Pool", false))
}

fn telemetry_workbench_screen(
    state: &StudioState,
    palette: LuminousPalette,
) -> Result<View, UiError> {
    let sidebar = workbench_sidebar(palette);
    let chart = LuminousTelemetryChart::new(palette, state.live_stream);
    let handle = chart.handle();
    let dag = SignalPulseDag::new(palette, state.dag_query);

    let main_pane = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                row_gap: Length::Points(16.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(
            ProximityRimCard::new(
                palette,
                node()
                    .style(Style {
                        layout: LayoutStyle {
                            flex_direction: FlexDirection::Column,
                            row_gap: Length::Points(10.0),
                            ..LayoutStyle::default()
                        },
                        ..Style::default()
                    })
                    .child(text(
                        "100,000-Sample LTTB Stream & Scrubber",
                        luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
                    ))
                    .child(chart.view())
                    .child(RangeScrubber::new(&handle).view()),
            )
            .view(),
        )
        .child(ProximityRimCard::new(palette, dag.view()).view());

    Ok(node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Stretch,
                width: Length::Percent(1.0),
                column_gap: Length::Points(16.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(sidebar)
        .child(main_pane))
}

fn control_matrix_screen(palette: LuminousPalette) -> Result<View, UiError> {
    let sw_a = signal(true).map_err(to_ui_err)?;
    let sw_b = signal(false).map_err(to_ui_err)?;

    let command_card = CometBorderTrail::new(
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
                "⌘K  Run WGSL Frame Capture & Optical Contrast Audit",
                luminous_text_style(LuminousTypeRole::Body, palette.text_primary),
            ))
            .child(LuminousKeycap::new(palette, "↵").view()),
    )
    .options(CometTrailOptions::default().mode(CometMode::OneShot))
    .padding(14.0)
    .view();

    let controls_row = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                column_gap: Length::Points(12.0),
                flex_wrap: FlexWrap::Wrap,
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(
            LuminousButton::new(palette, "Commit Shader")
                .variant(ButtonVariant::Primary)
                .view(),
        )
        .child(
            LuminousButton::new(palette, "Inspect Pass")
                .variant(ButtonVariant::Secondary)
                .view(),
        )
        .child(SquishSwitch::new(palette, "Optical rim", sw_a).view())
        .child(SquishSwitch::new(palette, "Subpixel lock", sw_b).view())
        .child(
            StatusCapsule::new(palette, "WGSL READY")
                .tone(StatusTone::Verified)
                .pulsing(false)
                .view(),
        );

    let table = virtual_telemetry_table(palette);

    Ok(node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                row_gap: Length::Points(16.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(command_card)
        .child(ProximityRimCard::new(palette, controls_row).view())
        .child(table))
}

fn virtual_telemetry_table(palette: LuminousPalette) -> View {
    const ROWS: [(&str, &str, &str, &str); 6] = [
        ("PASS-001", "AuroraLightField (WGSL)", "0.42 ms", "SETTLED"),
        (
            "PASS-002",
            "CometBorderTrail (TrimOffset)",
            "0.18 ms",
            "ACTIVE",
        ),
        (
            "PASS-003",
            "MaskedBackdropBlur (4-band)",
            "0.64 ms",
            "ACTIVE",
        ),
        (
            "PASS-004",
            "SubtreeReference Loupe 2.5×",
            "0.11 ms",
            "ZERO-COPY",
        ),
        (
            "PASS-005",
            "LTTB Telemetry Decimator",
            "0.29 ms",
            "100K PTS",
        ),
        ("PASS-006", "Vello GPU Scene Composite", "1.78 ms", "120 Hz"),
    ];

    let mut table = node()
        .semantics(NodeSemantics::new(
            SemanticRole::Table,
            "Virtual telemetry pass table",
        ))
        .style(Style {
            background: palette.plate,
            border_color: palette.border_strong,
            border_radii: CornerRadii::uniform(14.0),
            overflow: Overflow::Clip,
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                border_width: Edges::all(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        });

    for (idx, (id, pass, cost, status)) in ROWS.iter().enumerate() {
        let row = node()
            .style(Style {
                background: if idx % 2 == 0 {
                    palette.plate
                } else {
                    palette.well
                },
                border_color: palette.border_hairline,
                layout: LayoutStyle {
                    flex_direction: FlexDirection::Row,
                    align_items: Alignment::Center,
                    justify_content: ContentAlignment::SpaceBetween,
                    width: Length::Percent(1.0),
                    padding: Edges::symmetric(Length::Points(16.0), Length::Points(10.0)),
                    border_width: Edges {
                        bottom: 1.0,
                        ..Edges::all(0.0)
                    },
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .child(text(
                *id,
                luminous_text_style(LuminousTypeRole::MonoMeta, palette.cyan),
            ))
            .child(text(
                *pass,
                luminous_text_style(LuminousTypeRole::Body, palette.text_primary),
            ))
            .child(text(
                *cost,
                luminous_text_style(LuminousTypeRole::MonoMeta, palette.text_secondary),
            ))
            .child(text(
                *status,
                luminous_text_style(LuminousTypeRole::MonoMeta, palette.emerald),
            ));
        table = table.child(row);
    }
    table
}
