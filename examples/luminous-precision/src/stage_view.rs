//! Top frosted studio bar, View ① Main Stage, 8-Case Matrix, and floating overlays.

use crate::app::{StudioState, reactive_col, reactive_slot, to_ui_err};
use crate::{compare_view, gallery_view};
use oxiview::input::{NodeSemantics, PointerEventKind, SemanticRole};
use oxiview::luminous::{
    AnimatedBeamHub, BlurTextHeadline, BorderTrailLab, ButtonVariant, ClearGlassStudio,
    CursorGlowingGrid, DockItem, DualSpeedSegmented, DynamicStatusIsland, FlipMorphDialog,
    LuminousAppearance, LuminousButton, LuminousCommandItem, LuminousKeycap, LuminousPalette,
    LuminousScrollArea, LuminousSegmentOption, LuminousTelemetryChart, LuminousTypeRole,
    MultiPlaneParallaxCard, OpticalCommandPalette, OpticalDock, PrismLampHeader,
    ProgressiveBlurScroll, ProximityRimCard, RangeScrubber, RollingOdometer, SignalPulseDag,
    SpringOscilloscope, StatusCapsule, StatusTone, TextScrambleLab, luminous_text_style,
};
use oxiview::style::{
    Alignment, BoxShadow, ContentAlignment, Edges, FlexDirection, FlexWrap, LayoutStyle, Length,
    Overflow, Position, Style,
};
use oxiview::{Color, CornerRadii, PointerCursor, Slider, UiError, View, node, text};

/// Builds the complete root view: top studio bar, active view switcher, and overlays.
pub(crate) fn root_view(state: StudioState) -> Result<View, UiError> {
    let palette = state.palette();
    let app_signal = state.appearance;
    let hue_signal = state.accent_hue;
    let view_signal = state.active_view;
    let live_signal = state.live_stream;
    let rm_signal = state.reduced_motion;
    let flip_title_sig = state.flip_title;
    let flip_key_sig = state.flip_key;

    let bar_state = state.clone();
    let header = reactive_col(
        false,
        move || {
            Ok((
                app_signal.get()?,
                hue_signal.get()?.round() as i32,
                live_signal.get()?,
                rm_signal.get()?,
            ))
        },
        move |_| top_studio_bar(&bar_state),
    );

    let body_state = state.clone();
    let body = reactive_col(
        true,
        move || {
            Ok((
                app_signal.get()?,
                hue_signal.get()?.round() as i32,
                view_signal.get()?,
            ))
        },
        move |(_, _, active)| {
            let pal = body_state.palette();
            match active {
                1 => gallery_view::view(&body_state, pal),
                2 => compare_view::view(&body_state, pal),
                3 => clear_glass_studio_view(&body_state, pal),
                _ => main_stage_view(&body_state, pal),
            }
        },
    );

    let overlay_state = state;
    let overlays = reactive_slot(
        Style {
            hit_test: false,
            layout: LayoutStyle {
                position: Position::Absolute,
                inset: Edges::all(Length::Points(0.0)),
                ..LayoutStyle::default()
            },
            ..Style::default()
        },
        move || {
            Ok((
                app_signal.get()?,
                hue_signal.get()?.round() as i32,
                flip_title_sig.get()?,
                flip_key_sig.get()?,
            ))
        },
        move |_| stage_overlays(&overlay_state, overlay_state.palette()),
    );

    let root = node()
        .style(Style {
            background: palette.canvas,
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                height: Length::Percent(1.0),
                position: Position::Relative,
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(header)
        .child(body)
        .child(overlays);

    Ok(root)
}

fn top_studio_bar(state: &StudioState) -> Result<View, UiError> {
    let palette = state.palette();
    let brand = studio_brand(palette);
    let nav_tabs = DualSpeedSegmented::new(
        palette,
        "Studio view switcher",
        state.active_view,
        vec![
            LuminousSegmentOption::new("stage", "① 动态交互主舞台 (WGSL + Spring + FLIP)"),
            LuminousSegmentOption::new("gallery", "② 3 屏桌面工作台画廊"),
            LuminousSegmentOption::new("compare", "③ Before / After 对比"),
            LuminousSegmentOption::new("glass", "④ 毛玻璃工作台专场 (Clear Glass Studio)"),
        ],
    )
    .map_err(to_ui_err)?
    .view();
    let actions = top_bar_actions(state, palette);

    Ok(node()
        .semantics(NodeSemantics::new(SemanticRole::Toolbar, "Top studio bar"))
        .style(Style {
            background: palette.glass_fill,
            backdrop_blur: 20.0,
            border_color: palette.border_hairline,
            box_shadow: vec![BoxShadow {
                color: palette.catchlight,
                offset_x: 0.0,
                offset_y: 1.0,
                blur: 0.0,
                spread: 0.0,
                inset: true,
            }],
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                justify_content: ContentAlignment::SpaceBetween,
                width: Length::Percent(1.0),
                min_height: Length::Points(54.0),
                padding: Edges::symmetric(Length::Points(16.0), Length::Points(8.0)),
                border_width: Edges {
                    bottom: 1.0,
                    ..Edges::all(0.0)
                },
                column_gap: Length::Points(12.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(brand)
        .child(nav_tabs)
        .child(actions))
}

fn top_bar_actions(state: &StudioState, palette: LuminousPalette) -> View {
    let live = state.live_stream.get().unwrap_or(true);
    let reduced = state.reduced_motion.get().unwrap_or(false);
    let is_light = palette.appearance == LuminousAppearance::PorcelainLight;

    let power_state = state.clone();
    let power_label = if live {
        "120.0 FPS · LIVE STREAM"
    } else {
        "0.0 FPS · SETTLED"
    };
    let power_tone = if live {
        StatusTone::Verified
    } else {
        StatusTone::Telemetry
    };
    let power_capsule = node()
        .semantics(NodeSemantics::new(
            SemanticRole::Button,
            "Power mode toggle",
        ))
        .style(Style {
            cursor: Some(PointerCursor::Hand),
            layout: LayoutStyle {
                align_items: Alignment::Center,
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .on_pointer(move |ev, _tree, _commands| {
            if matches!(ev.kind, PointerEventKind::Down) {
                power_state.toggle_live_stream();
            }
        })
        .child(
            StatusCapsule::new(palette, power_label)
                .tone(power_tone)
                .pulsing(live && !reduced)
                .view(),
        );

    let replay_state = state.clone();
    let replay_btn = LuminousButton::new(palette, "↻ 重播入场")
        .variant(ButtonVariant::Ghost)
        .on_click(move || replay_state.request_replay())
        .view();

    let cmd_state = state.clone();
    let cmd_btn = LuminousButton::new(palette, "⌘K")
        .variant(ButtonVariant::Secondary)
        .on_click(move || {
            let open = cmd_state.palette_open.get().unwrap_or(false);
            let _ = cmd_state.palette_open.set(!open);
        })
        .view();

    let theme_state = state.clone();
    let theme_btn = LuminousButton::new(palette, if is_light { "深色" } else { "浅色" })
        .variant(ButtonVariant::Secondary)
        .on_click(move || theme_state.toggle_appearance())
        .view();

    let rm_state = state.clone();
    let rm_btn = LuminousButton::new(palette, if reduced { "RM: 开" } else { "RM: 关" })
        .variant(ButtonVariant::Ghost)
        .on_click(move || rm_state.toggle_reduced_motion())
        .view();

    node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                column_gap: Length::Points(8.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(power_capsule)
        .child(replay_btn)
        .child(cmd_btn)
        .child(theme_btn)
        .child(rm_btn)
}

fn studio_brand(palette: LuminousPalette) -> View {
    let dot = |color: Color| {
        node().style(Style {
            background: color,
            border_radii: CornerRadii::uniform(5.0),
            layout: LayoutStyle {
                width: Length::Points(10.0),
                height: Length::Points(10.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
    };
    let badge = node()
        .style(Style {
            background: palette.obsidian_core,
            border_color: palette.iris,
            border_radii: CornerRadii::uniform(6.0),
            layout: LayoutStyle {
                width: Length::Points(22.0),
                height: Length::Points(22.0),
                align_items: Alignment::Center,
                justify_content: ContentAlignment::Center,
                border_width: Edges::all(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            "O",
            luminous_text_style(LuminousTypeRole::ControlLabel, palette.incandescent),
        ));

    node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                column_gap: Length::Points(8.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(dot(palette.rose))
        .child(dot(palette.amber))
        .child(dot(palette.emerald))
        .child(badge)
        .child(text(
            "oxiview · Luminous Precision",
            luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
        ))
}

fn main_stage_view(state: &StudioState, palette: LuminousPalette) -> Result<View, UiError> {
    let hero = hero_shell(state, palette)?;
    let bento = primary_bento_row(state, palette)?;
    let matrix = primitives_matrix_section(state, palette)?;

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
                row_gap: Length::Points(20.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(hero)
        .child(bento)
        .child(matrix);

    Ok(node()
        .style(Style {
            layout: LayoutStyle {
                flex_grow: 1.0,
                width: Length::Percent(1.0),
                height: Length::Percent(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(LuminousScrollArea::new(palette).vertical("Main stage scroll", stack)))
}

fn hero_shell(state: &StudioState, palette: LuminousPalette) -> Result<View, UiError> {
    let aurora_bg = state.aurora.borrow().mount_on(node().style(Style {
        hit_test: false,
        border_radii: CornerRadii::uniform(18.0),
        layout: LayoutStyle {
            position: Position::Absolute,
            inset: Edges::all(Length::Points(0.0)),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }));

    let live_sig = state.live_stream;
    let rm_sig = state.reduced_motion;
    let badge = reactive_slot(
        Style::default(),
        move || Ok((live_sig.get()?, rm_sig.get()?)),
        move |(live, reduced)| {
            Ok(
                StatusCapsule::new(palette, "WGSL OKLCH AURORA · 240Hz SPRING · 0.0 FPS IDLE")
                    .tone(StatusTone::Telemetry)
                    .pulsing(live && !reduced)
                    .view(),
            )
        },
    );

    let headline = BlurTextHeadline::new(palette, "Native Desktop UI with Optical Precision");
    *state.handles.blur_headline.borrow_mut() = Some(headline.handle());

    let commit_state = state.clone();
    let commit_btn = LuminousButton::reactive(palette, state.commit_label)
        .variant(ButtonVariant::Primary)
        .magnetic(true)
        .on_click(move || commit_state.trigger_commit())
        .view();

    let tour_state = state.clone();
    let tour_btn = LuminousButton::new(palette, "▶ 自动编排巡礼")
        .variant(ButtonVariant::Secondary)
        .on_click(move || {
            let active = tour_state.tour_active.get().unwrap_or(false);
            let _ = tour_state.tour_active.set(!active);
        })
        .view();

    let jitter_state = state.clone();
    let jitter_btn = LuminousButton::new(palette, "🎲 波动滚轮数字")
        .variant(ButtonVariant::Secondary)
        .on_click(move || jitter_state.jitter_odometers())
        .view();

    let action_row = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                column_gap: Length::Points(10.0),
                flex_wrap: FlexWrap::Wrap,
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(commit_btn)
        .child(tour_btn)
        .child(jitter_btn)
        .child(LuminousKeycap::new(palette, "⌘K").view());

    let metrics_strip = hero_metrics_strip(state, palette)?;

    let content = node()
        .style(Style {
            layout: LayoutStyle {
                position: Position::Relative,
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                padding: Edges::all(Length::Points(24.0)),
                row_gap: Length::Points(16.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(badge)
        .child(headline.view())
        .child(action_row)
        .child(metrics_strip);

    Ok(node()
        .semantics(NodeSemantics::new(SemanticRole::Region, "Hero stage"))
        .style(Style {
            background: palette.base,
            border_color: palette.border_strong,
            border_radii: CornerRadii::uniform(18.0),
            overflow: Overflow::Clip,
            layout: LayoutStyle {
                position: Position::Relative,
                width: Length::Percent(1.0),
                border_width: Edges::all(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(aurora_bg)
        .child(content))
}

fn hero_metrics_strip(state: &StudioState, palette: LuminousPalette) -> Result<View, UiError> {
    let odo_frame = RollingOdometer::reactive(palette, state.frame_time_text)
        .label("FRAME TIME (p95)")
        .unit("ms");
    *state.handles.frame_odometer.borrow_mut() = Some(odo_frame.handle());

    let odo_rows = RollingOdometer::reactive(palette, state.rows_text)
        .label("VIRTUAL ROWS @ 120Hz")
        .unit("rows");
    *state.handles.rows_odometer.borrow_mut() = Some(odo_rows.handle());

    let odo_encode = RollingOdometer::reactive(palette, state.encode_text)
        .label("SCENE ENCODE (µs)")
        .unit("µs");
    *state.handles.encode_odometer.borrow_mut() = Some(odo_encode.handle());

    let hue_val = state.accent_hue.get().unwrap_or(238.0).round() as i32;
    let hue_card = node()
        .style(Style {
            background: palette.glass_fill,
            border_color: palette.border_hairline,
            border_radii: CornerRadii::uniform(12.0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                min_width: Length::Points(220.0),
                padding: Edges::symmetric(Length::Points(14.0), Length::Points(10.0)),
                row_gap: Length::Points(6.0),
                border_width: Edges::all(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            format!("OKLCH ACCENT HUE · {hue_val}°"),
            luminous_text_style(LuminousTypeRole::MonoMeta, palette.text_secondary),
        ))
        .child(
            Slider::new(state.accent_hue, 175.0..=320.0)
                .step(1.0)
                .label("OKLCH Accent Hue")
                .view(),
        );

    Ok(node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Stretch,
                width: Length::Percent(1.0),
                column_gap: Length::Points(14.0),
                row_gap: Length::Points(12.0),
                flex_wrap: FlexWrap::Wrap,
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(odo_frame.view())
        .child(odo_rows.view())
        .child(odo_encode.view())
        .child(hue_card))
}

fn primary_bento_row(state: &StudioState, palette: LuminousPalette) -> Result<View, UiError> {
    let chart = LuminousTelemetryChart::new(palette, state.live_stream);
    let chart_handle = chart.handle();
    *state.handles.telemetry.borrow_mut() = Some(chart_handle.clone());
    let telemetry_body = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                row_gap: Length::Points(10.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            "100k LTTB Frame Telemetry & Scrubber",
            luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
        ))
        .child(chart.view())
        .child(RangeScrubber::new(&chart_handle).view());

    let s1 = state.clone();
    let tile_telemetry = ProximityRimCard::new(palette, telemetry_body)
        .shared_layout_key("bento-telemetry")
        .on_inspect(move || s1.open_flip("bento-telemetry", "100k LTTB Telemetry Inspector"))
        .view();

    let scope = SpringOscilloscope::new(palette).map_err(to_ui_err)?;
    *state.handles.oscilloscope.borrow_mut() = Some(scope.handle());
    let osc_body = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                row_gap: Length::Points(10.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            "240Hz Spring Oscilloscope & 0ms Lock",
            luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
        ))
        .child(scope.view());

    let s2 = state.clone();
    let tile_osc = ProximityRimCard::new(palette, osc_body)
        .shared_layout_key("bento-oscilloscope")
        .on_inspect(move || s2.open_flip("bento-oscilloscope", "Spring Oscilloscope Inspector"))
        .view();

    let dag = SignalPulseDag::new(palette, state.dag_query);
    *state.handles.dag.borrow_mut() = Some(dag.handle());
    let dag_body = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                row_gap: Length::Points(10.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            "Signal Pulse DAG & Shift 2.5× Optical Loupe",
            luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
        ))
        .child(dag.view());

    let s3 = state.clone();
    let tile_dag = ProximityRimCard::new(palette, dag_body)
        .shared_layout_key("bento-dag")
        .on_inspect(move || s3.open_flip("bento-dag", "Signal Pulse DAG Inspector"))
        .view();

    let wrap_tile = |tile: View| {
        node()
            .style(Style {
                layout: LayoutStyle {
                    flex_grow: 1.0,
                    min_width: Length::Points(420.0),
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .child(tile)
    };

    Ok(node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Stretch,
                width: Length::Percent(1.0),
                column_gap: Length::Points(16.0),
                row_gap: Length::Points(16.0),
                flex_wrap: FlexWrap::Wrap,
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(wrap_tile(tile_telemetry))
        .child(wrap_tile(tile_osc))
        .child(wrap_tile(tile_dag)))
}

fn primitives_matrix_section(
    state: &StudioState,
    palette: LuminousPalette,
) -> Result<View, UiError> {
    let filter_bar = DualSpeedSegmented::new(
        palette,
        "Primitive category filter",
        state.matrix_filter,
        vec![
            LuminousSegmentOption::new("all", "全部 (9)"),
            LuminousSegmentOption::new("rim", "光学边框 & 聚光"),
            LuminousSegmentOption::new("morph", "毛玻璃 & 灵动形态"),
            LuminousSegmentOption::new("beam", "拓扑光束 & 字符"),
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
            "9-Case Advanced Optical & Kinetic Primitive Matrix",
            luminous_text_style(LuminousTypeRole::SectionTitle, palette.text_primary),
        ))
        .child(filter_bar);

    let filter_signal = state.matrix_filter;
    let matrix_state = state.clone();
    let grid = reactive_col(
        false,
        move || filter_signal.get(),
        move |category| primitives_grid(&matrix_state, palette, category),
    );

    Ok(node()
        .semantics(NodeSemantics::new(
            SemanticRole::Region,
            "Optical primitive matrix",
        ))
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                row_gap: Length::Points(14.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(header)
        .child(grid))
}

fn primitives_grid(
    state: &StudioState,
    palette: LuminousPalette,
    category: usize,
) -> Result<View, UiError> {
    let mut cards: Vec<View> = Vec::with_capacity(8);
    if category == 0 || category == 1 {
        let border_lab = BorderTrailLab::new(palette).map_err(to_ui_err)?;
        *state.handles.border_lab.borrow_mut() = Some(border_lab.handle());
        cards.push(matrix_card(
            palette,
            "01 · BorderTrailLab",
            border_lab.view(),
        ));
        cards.push(matrix_card(
            palette,
            "02 · CursorGlowingGrid",
            CursorGlowingGrid::new(palette).view(),
        ));
        let lamp = PrismLampHeader::new(palette);
        *state.handles.prism_lamp.borrow_mut() = Some(lamp.handle());
        cards.push(matrix_card(palette, "05 · PrismLampHeader", lamp.view()));
    }
    if category == 0 || category == 2 {
        let island = DynamicStatusIsland::new(palette);
        *state.handles.island.borrow_mut() = Some(island.handle());
        cards.push(matrix_card(
            palette,
            "03 · DynamicStatusIsland",
            island.view(),
        ));
        let blur = ProgressiveBlurScroll::new(palette);
        *state.handles.progressive_blur.borrow_mut() = Some(blur.handle());
        cards.push(matrix_card(
            palette,
            "04 · ProgressiveBlurScroll",
            blur.view(),
        ));
        cards.push(matrix_card(
            palette,
            "08 · MultiPlaneParallaxCard",
            MultiPlaneParallaxCard::new(palette).view(),
        ));
    }
    if category == 0 || category == 3 {
        let beam = AnimatedBeamHub::new(palette, state.live_stream);
        *state.handles.beam_hub.borrow_mut() = Some(beam.handle());
        cards.push(matrix_card(palette, "06 · AnimatedBeamHub", beam.view()));
        let scramble = TextScrambleLab::new(palette);
        *state.handles.scramble_lab.borrow_mut() = Some(scramble.handle());
        cards.push(matrix_card(
            palette,
            "07 · TextScrambleLab",
            scramble.view(),
        ));
    }
    if category == 0 || category == 2 {
        let studio = ClearGlassStudio::new(palette)
            .map_err(to_ui_err)?
            .min_height(560.0);
        *state.handles.clear_glass.borrow_mut() = Some(studio.handle());
        cards.push(matrix_full_width_card(
            palette,
            "09 · ClearGlassStudio",
            studio.view(),
        ));
    }

    let mut row = node().style(Style {
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Stretch,
            width: Length::Percent(1.0),
            column_gap: Length::Points(16.0),
            row_gap: Length::Points(16.0),
            flex_wrap: FlexWrap::Wrap,
            ..LayoutStyle::default()
        },
        ..Style::default()
    });
    for card in cards {
        row = row.child(card);
    }
    Ok(row)
}

fn matrix_card(palette: LuminousPalette, title: &str, child: View) -> View {
    let body = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                row_gap: Length::Points(10.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            title,
            luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
        ))
        .child(child);

    node()
        .style(Style {
            layout: LayoutStyle {
                flex_grow: 1.0,
                min_width: Length::Points(640.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(ProximityRimCard::new(palette, body).view())
}

fn matrix_full_width_card(palette: LuminousPalette, title: &str, child: View) -> View {
    let body = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                row_gap: Length::Points(10.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            title,
            luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
        ))
        .child(child);

    node()
        .style(Style {
            layout: LayoutStyle {
                width: Length::Percent(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(ProximityRimCard::new(palette, body).view())
}

fn clear_glass_studio_view(state: &StudioState, palette: LuminousPalette) -> Result<View, UiError> {
    let studio = ClearGlassStudio::new(palette)
        .map_err(to_ui_err)?
        .min_height(710.0);
    *state.handles.clear_glass.borrow_mut() = Some(studio.handle());

    let content = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                padding: Edges {
                    left: Length::Points(24.0),
                    right: Length::Points(24.0),
                    top: Length::Points(18.0),
                    bottom: Length::Points(88.0),
                },
                row_gap: Length::Points(14.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(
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
                    "④ Clear Glass Studio · Dual-Rail Frosted Matte vs. Clear Liquid Glass",
                    luminous_text_style(LuminousTypeRole::SectionTitle, palette.text_primary),
                ))
                .child(
                    StatusCapsule::new(palette, "σ 30pt FROSTED ↔ σ 16pt CLEAR LIQUID GLASS")
                        .tone(StatusTone::Telemetry)
                        .pulsing(false)
                        .view(),
                ),
        )
        .child(studio.view());

    Ok(node()
        .style(Style {
            layout: LayoutStyle {
                flex_grow: 1.0,
                width: Length::Percent(1.0),
                height: Length::Percent(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(LuminousScrollArea::new(palette).vertical("Clear glass studio scroll", content)))
}

fn stage_overlays(state: &StudioState, palette: LuminousPalette) -> Result<View, UiError> {
    let flip_title = state
        .flip_title
        .get()
        .unwrap_or_else(|_| "Optical Inspector".into());
    let flip_key = state
        .flip_key
        .get()
        .unwrap_or_else(|_| "bento-telemetry".into());

    let flip_dialog = FlipMorphDialog::new(palette, state.flip_open, flip_title, move || {
        Ok(node()
            .style(Style {
                layout: LayoutStyle {
                    flex_direction: FlexDirection::Column,
                    row_gap: Length::Points(10.0),
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .child(text(
                "Shared-layout FLIP morph with Presence delayed exit and ESC focus restore.",
                luminous_text_style(LuminousTypeRole::Body, palette.text_secondary),
            ))
            .child(
                StatusCapsule::new(palette, "FLIP MORPH · SHARED LAYOUT ACTIVE")
                    .tone(StatusTone::Telemetry)
                    .pulsing(false)
                    .view(),
            ))
    })
    .shared_layout_key(flip_key)
    .width(560.0)
    .view();

    let dock = bottom_optical_dock(state, palette);
    let palette_modal = command_palette_modal(state, palette)?;

    Ok(node()
        .style(Style {
            hit_test: false,
            layout: LayoutStyle {
                position: Position::Absolute,
                inset: Edges::all(Length::Points(0.0)),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(dock)
        .child(flip_dialog)
        .child(palette_modal))
}

fn bottom_optical_dock(state: &StudioState, palette: LuminousPalette) -> View {
    let s1 = state.clone();
    let s2 = state.clone();
    let s3 = state.clone();
    let s4 = state.clone();
    let s5 = state.clone();
    let s6 = state.clone();
    let s7 = state.clone();
    let items = vec![
        DockItem::new("stage", "①", "Main Stage", move || {
            let _ = s1.active_view.set_if_changed(0);
        }),
        DockItem::new("gallery", "②", "3-Screen Gallery", move || {
            let _ = s2.active_view.set_if_changed(1);
        }),
        DockItem::new("compare", "③", "Before / After", move || {
            let _ = s3.active_view.set_if_changed(2);
        }),
        DockItem::new("glass", "🫧", "Clear Glass Studio", move || {
            let _ = s4.active_view.set_if_changed(3);
        }),
        DockItem::new("odometer", "🎲", "Jitter Metrics", move || {
            s5.jitter_odometers();
        }),
        DockItem::new("theme", "◐", "Toggle Dark/Light", move || {
            s6.toggle_appearance();
        }),
        DockItem::new("palette", "⌘K", "Command Palette", move || {
            let open = s7.palette_open.get().unwrap_or(false);
            let _ = s7.palette_open.set(!open);
        }),
    ];

    node()
        .style(Style {
            hit_test: false,
            layout: LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    bottom: Length::Points(14.0),
                    left: Length::Points(0.0),
                    right: Length::Points(0.0),
                    top: Length::Auto,
                },
                flex_direction: FlexDirection::Row,
                justify_content: ContentAlignment::Center,
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(OpticalDock::new(palette, items).view())
}

fn command_palette_modal(state: &StudioState, palette: LuminousPalette) -> Result<View, UiError> {
    let s1 = state.clone();
    let s2 = state.clone();
    let s3 = state.clone();
    let s4 = state.clone();
    let s5 = state.clone();
    let s6 = state.clone();
    let s7 = state.clone();
    let s8 = state.clone();
    let items = vec![
        LuminousCommandItem::new("view-stage", "Switch to View ① Main Stage", move || {
            let _ = s1.active_view.set_if_changed(0);
        })
        .group("Views")
        .shortcut("1"),
        LuminousCommandItem::new(
            "view-gallery",
            "Switch to View ② 3-Screen Workbench Gallery",
            move || {
                let _ = s2.active_view.set_if_changed(1);
            },
        )
        .group("Views")
        .shortcut("2"),
        LuminousCommandItem::new(
            "view-compare",
            "Switch to View ③ Before / After Split Comparison",
            move || {
                let _ = s3.active_view.set_if_changed(2);
            },
        )
        .group("Views")
        .shortcut("3"),
        LuminousCommandItem::new(
            "view-clear-glass",
            "🫧 打开 Clear Glass 液态毛玻璃双轨工作台",
            move || {
                let _ = s8.active_view.set_if_changed(3);
            },
        )
        .group("Views")
        .shortcut("4"),
        LuminousCommandItem::new(
            "toggle-appearance",
            "Toggle Obsidian Dark / Porcelain Light",
            move || {
                s4.toggle_appearance();
            },
        )
        .group("Appearance")
        .shortcut("⇧⌘L"),
        LuminousCommandItem::new(
            "toggle-power",
            "Toggle 120.0 FPS Live Stream / 0.0 FPS Settled",
            move || {
                s5.toggle_live_stream();
            },
        )
        .group("Power")
        .shortcut("⇧⌘P"),
        LuminousCommandItem::new("toggle-rm", "Toggle Reduce Motion Policy", move || {
            s6.toggle_reduced_motion();
        })
        .group("Accessibility"),
        LuminousCommandItem::new(
            "open-flip",
            "Inspect Telemetry Surface (FLIP Morph)",
            move || {
                s7.open_flip("bento-telemetry", "100k LTTB Telemetry Inspector");
            },
        )
        .group("Inspector")
        .shortcut("⤢"),
    ];

    Ok(
        OpticalCommandPalette::new(palette, state.palette_open, items)
            .map_err(to_ui_err)?
            .view(),
    )
}
