//! View ②: Self-drawn Workbench gallery.

use crate::app::{StudioState, reactive_col, to_ui_err};
use oxiview::input::{NodeSemantics, SemanticRole};
use oxiview::luminous::{
    ButtonVariant, CometBorderTrail, CometMode, CometTrailOptions, DualSpeedSegmented,
    LuminousButton, LuminousPalette, LuminousScrollArea, LuminousSegmentOption,
    LuminousTelemetryChart, LuminousTypeRole, ProximityRimCard, SignalPulseDag, SquishSwitch,
    StatusCapsule, StatusTone, TelemetryChartHandle, TelemetryMode, luminous_text_style,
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
            LuminousSegmentOption::new("showcase", "Overview"),
            LuminousSegmentOption::new("workbench", "Telemetry"),
            LuminousSegmentOption::new("matrix", "Controls"),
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
            "Workbench gallery",
            luminous_text_style(LuminousTypeRole::SectionTitle, palette.text_primary),
        ))
        .child(switcher);

    let screen_signal = state.gallery_screen;
    let body_state = state.clone();
    let content = reactive_col(
        false,
        {
            let live = state.live_stream;
            move || {
                let screen = screen_signal.get()?;
                Ok((screen, screen == 0 && live.get()?))
            }
        },
        move |(screen, _)| match screen {
            1 => telemetry_workbench_screen(&body_state, palette),
            2 => control_matrix_screen(&body_state, palette),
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
                    bottom: Length::Points(24.0),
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
                StatusCapsule::new(palette, "ORBIT PREVIEW")
                    .tone(StatusTone::Telemetry)
                    .pulsing(live)
                    .view(),
            )
            .child(text(
                "Constant-speed border trail",
                luminous_text_style(LuminousTypeRole::SectionTitle, palette.text_primary),
            ))
            .child(text(
                "Follow the bright tip around each corner. Pause playback to freeze the highlight.",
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
                    StatusCapsule::new(palette, "DESIGN TARGET")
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

fn workbench_sidebar(
    palette: LuminousPalette,
    chart: &TelemetryChartHandle,
) -> Result<View, UiError> {
    let mode = signal("Live".to_owned()).map_err(to_ui_err)?;
    let mut rail = node()
        .semantics(NodeSemantics::new(
            SemanticRole::Region,
            "Telemetry playback",
        ))
        .style(Style {
            background: palette.base,
            border_radii: CornerRadii::uniform(14.),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Points(192.),
                padding: Edges::all(Length::Points(16.)),
                row_gap: Length::Points(12.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(text(
            "Signal preset",
            luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
        ))
        .child(
            text(
                "",
                luminous_text_style(LuminousTypeRole::Body, palette.text_secondary),
            )
            .bind_text(move || Ok(format!("Preset  /  {}", mode.get()?))),
        );
    for (name, preset) in [
        ("Live", TelemetryMode::Live),
        ("Burst", TelemetryMode::Burst),
        ("Calm", TelemetryMode::Calm),
    ] {
        let chart = chart.clone();
        rail = rail.child(
            LuminousButton::new(palette, name)
                .variant(ButtonVariant::Secondary)
                .on_activate(move |tree, at| {
                    chart.set_mode(tree, preset, at)?;
                    mode.set_if_changed(name.to_owned()).map_err(to_ui_err)?;
                    Ok(())
                })
                .view(),
        );
    }
    Ok(rail.child(text(
        "Drag the range below the chart to inspect another part of the stream.",
        luminous_text_style(LuminousTypeRole::Body, palette.text_secondary),
    )))
}

fn telemetry_workbench_screen(
    state: &StudioState,
    palette: LuminousPalette,
) -> Result<View, UiError> {
    let chart = LuminousTelemetryChart::new(palette, state.chart_playback.enabled);
    let handle = chart.handle();
    let sidebar = workbench_sidebar(palette, &handle)?;
    *state.handles.telemetry.borrow_mut() = Some(handle);
    let dag = SignalPulseDag::new(palette, state.dag_query);
    *state.handles.dag.borrow_mut() = Some(dag.handle());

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
                        "Frame telemetry   /   100k simulated samples",
                        luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
                    ))
                    .child(state.chart_playback.track(chart.view())),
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

fn control_matrix_screen(state: &StudioState, palette: LuminousPalette) -> Result<View, UiError> {
    let commit = state.clone();
    let inspect = state.clone();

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
                "Keyboard and pointer controls",
                luminous_text_style(LuminousTypeRole::Body, palette.text_primary),
            )),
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
            LuminousButton::reactive(palette, state.commit_label)
                .on_click(move || commit.trigger_commit())
                .variant(ButtonVariant::Primary)
                .view(),
        )
        .child(
            LuminousButton::new(palette, "Inspect chart")
                .on_click(move || inspect.open_flip("bento-telemetry", "Frame telemetry"))
                .variant(ButtonVariant::Secondary)
                .view(),
        )
        .child(text(
            "Play stream",
            luminous_text_style(LuminousTypeRole::ControlLabel, palette.text_secondary),
        ))
        .child(SquishSwitch::new(palette, "Play stream", state.live_stream).view())
        .child(text(
            "Reduce motion",
            luminous_text_style(LuminousTypeRole::ControlLabel, palette.text_secondary),
        ))
        .child(SquishSwitch::new(palette, "Reduce motion", state.reduced_motion).view())
        .child(
            StatusCapsule::new(palette, "SIMULATED PASSES")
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
