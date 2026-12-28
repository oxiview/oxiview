//! Top frosted studio bar, View ① Main Stage, 9-Case Matrix, and floating overlays.

use crate::app::{StudioState, reactive_col, reactive_slot, to_ui_err};
use crate::{compare_view, gallery_view};
use oxiview::input::{NodeSemantics, SemanticRole};
use oxiview::luminous::{
    AnimatedBeamHub, BlurTextHeadline, BorderTrailLab, ButtonVariant, ClearGlassStudio,
    CursorGlowingGrid, DockItem, DualSpeedSegmented, DynamicStatusIsland, FlipMorphDialog,
    LuminousAppearance, LuminousButton, LuminousCommandItem, LuminousPalette, LuminousScrollArea,
    LuminousSegmentOption, LuminousTelemetryChart, LuminousTypeRole, MultiPlaneParallaxCard,
    OpticalCommandPalette, OpticalDock, PrismLampHeader, ProgressiveBlurScroll, ProximityRimCard,
    RollingOdometer, SignalPulseDag, SpringOscilloscope, StatusCapsule, StatusTone,
    TextScrambleLab, luminous_text_style,
};
use oxiview::style::{
    Alignment, BoxShadow, ContentAlignment, Edges, FlexDirection, FlexWrap, LayoutStyle, Length,
    Overflow, Position, Style,
};
use oxiview::widgets::{Icon, IconName};
use oxiview::{CornerRadii, Slider, UiError, View, node, text};

/// Builds the complete root view: top studio bar, active view switcher, and overlays.
pub(crate) fn root_view(state: StudioState) -> Result<View, UiError> {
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
        move || Ok((app_signal.get()?, live_signal.get()?, rm_signal.get()?)),
        move |_| top_studio_bar(&bar_state),
    );

    let body_state = state.clone();
    let body = reactive_col(
        true,
        move || Ok((app_signal.get()?, view_signal.get()?)),
        move |(_, active)| {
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
                flip_title_sig.get()?,
                flip_key_sig.get()?,
            ))
        },
        move |_| stage_overlays(&overlay_state, overlay_state.palette()),
    );

    let root = node()
        .bind_style(move || {
            Ok(Style {
                background: LuminousPalette::for_appearance(app_signal.get()?, hue_signal.get()?)
                    .canvas,
                layout: LayoutStyle {
                    flex_direction: FlexDirection::Column,
                    width: Length::Percent(1.0),
                    height: Length::Percent(1.0),
                    position: Position::Relative,
                    padding: Edges {
                        bottom: Length::Points(80.0),
                        ..Edges::all(Length::Points(0.0))
                    },
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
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
            LuminousSegmentOption::new("stage", "Stage"),
            LuminousSegmentOption::new("gallery", "Gallery"),
            LuminousSegmentOption::new("compare", "Compare"),
            LuminousSegmentOption::new("glass", "Glass"),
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
                flex_wrap: FlexWrap::Wrap,
                row_gap: Length::Points(8.0),
                min_height: Length::Points(56.0),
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
    let power_capsule = LuminousButton::new(palette, if live { "Pause" } else { "Resume" })
        .variant(ButtonVariant::Ghost)
        .on_click(move || power_state.toggle_live_stream())
        .view();

    let replay_state = state.clone();
    let replay_btn = LuminousButton::new(palette, "Replay")
        .variant(ButtonVariant::Ghost)
        .on_click(move || replay_state.request_replay())
        .view();

    let cmd_state = state.clone();
    let cmd_btn = LuminousButton::new(
        palette,
        if cfg!(target_os = "macos") {
            "Cmd K"
        } else {
            "Ctrl K"
        },
    )
    .variant(ButtonVariant::Secondary)
    .on_click(move || {
        let open = cmd_state.palette_open.get().unwrap_or(false);
        let _ = cmd_state.palette_open.set(!open);
    })
    .view();

    let theme_state = state.clone();
    let theme_btn = LuminousButton::new(palette, if is_light { "Dark" } else { "Light" })
        .variant(ButtonVariant::Secondary)
        .on_click(move || theme_state.toggle_appearance())
        .view();

    let rm_state = state.clone();
    let rm_btn = LuminousButton::new(palette, if reduced { "Motion off" } else { "Motion on" })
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
    node()
        .style(Style {
            layout: LayoutStyle {
                align_items: Alignment::Center,
                column_gap: Length::Points(8.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(
            Icon::new(IconName::Sparkles)
                .size(22.0)
                .color(palette.iris)
                .view(),
        )
        .child(text(
            "oxiview",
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
                    bottom: Length::Points(24.0),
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
            Ok(StatusCapsule::new(
                palette,
                if live && !reduced {
                    "LIVE  /  SIMULATED DATA"
                } else {
                    "PAUSED  /  SIMULATED DATA"
                },
            )
            .tone(StatusTone::Telemetry)
            .pulsing(false)
            .view())
        },
    );

    let headline = BlurTextHeadline::new(palette, "Luminous Precision");
    *state.handles.blur_headline.borrow_mut() = Some(headline.handle());

    let action_row = hero_actions(state, palette);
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
        .on_mount({
            let id = state.handles.hero.clone();
            move |hero| id.set(Some(hero))
        })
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

fn hero_actions(state: &StudioState, palette: LuminousPalette) -> View {
    let commit_state = state.clone();
    let commit_btn = LuminousButton::reactive(palette, state.commit_label)
        .variant(ButtonVariant::Primary)
        .on_click(move || commit_state.trigger_commit())
        .view();

    let tour_state = state.clone();
    let tour_btn = LuminousButton::reactive(palette, state.tour_label)
        .variant(ButtonVariant::Secondary)
        .on_click(move || {
            let active = tour_state.tour_active.get().unwrap_or(false);
            let _ = tour_state.tour_active.set(!active);
            let _ = tour_state.tour_label.set(if active {
                "Start tour".into()
            } else {
                "Stop tour".into()
            });
        })
        .view();

    let jitter_state = state.clone();
    let jitter_btn = LuminousButton::new(palette, "Shuffle metrics")
        .variant(ButtonVariant::Secondary)
        .on_click(move || jitter_state.jitter_odometers())
        .view();

    node()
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

    let hue = state.accent_hue;
    let metric = |label: &str, value: View| {
        node()
            .style(Style {
                layout: LayoutStyle {
                    flex_direction: FlexDirection::Column,
                    row_gap: Length::Points(4.0),
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .child(text(
                label,
                luminous_text_style(LuminousTypeRole::ControlLabel, palette.text_secondary),
            ))
            .child(value)
    };
    let hue_card = node()
        .style(Style {
            background: palette.glass_fill,
            border_color: palette.border_hairline,
            border_radii: CornerRadii::uniform(12.0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Points(256.0),
                padding: Edges::symmetric(Length::Points(14.0), Length::Points(10.0)),
                row_gap: Length::Points(6.0),
                border_width: Edges::all(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(
            text(
                "",
                luminous_text_style(LuminousTypeRole::ControlLabel, palette.text_primary),
            )
            .bind_text(move || Ok(format!("Accent hue   {:.0}°", hue.get()?))),
        )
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
        .child(metric("Frame time · p95", odo_frame.view()))
        .child(metric("Virtual rows", odo_rows.view()))
        .child(metric("Scene encode", odo_encode.view()))
        .child(node().style(Style {
            layout: LayoutStyle {
                flex_grow: 1.0,
                ..Default::default()
            },
            ..Default::default()
        }))
        .child(hue_card))
}

fn primary_bento_row(state: &StudioState, palette: LuminousPalette) -> Result<View, UiError> {
    let chart = LuminousTelemetryChart::new(palette, state.chart_playback.enabled);
    *state.handles.telemetry.borrow_mut() = Some(chart.handle());
    let scope =
        SpringOscilloscope::with_signals(palette, state.profile, state.damping, state.guides)
            .map_err(to_ui_err)?;
    *state.handles.oscilloscope.borrow_mut() = Some(scope.handle());
    let dag = SignalPulseDag::new(palette, state.dag_query);
    *state.handles.dag.borrow_mut() = Some(dag.handle());

    let pair = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Length::Points(16.0),
                row_gap: Length::Points(16.0),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(inspectable_tile(
            state,
            palette,
            "bento-telemetry",
            "Frame telemetry   /   100k samples",
            state.chart_playback.track(chart.view()),
            670.0,
        ))
        .child(inspectable_tile(
            state,
            palette,
            "bento-oscilloscope",
            "Spring response",
            scope.view(),
            520.0,
        ));
    Ok(node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                row_gap: Length::Points(16.0),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(pair)
        .child(
            node()
                .style(Style {
                    layout: LayoutStyle {
                        flex_direction: FlexDirection::Row,
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .child(inspectable_tile(
                    state,
                    palette,
                    "bento-dag",
                    "Signal flow   /   Drag nodes or hold Shift for a 2.5× loupe",
                    dag.view(),
                    800.0,
                )),
        ))
}

fn inspectable_tile(
    state: &StudioState,
    palette: LuminousPalette,
    key: &'static str,
    title: &'static str,
    child: View,
    basis: f64,
) -> View {
    let owner = state.clone();
    let open = state.flip_open;
    let source = state.flip_key;
    let body = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                row_gap: Length::Points(16.0),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(
            node()
                .style(Style {
                    layout: LayoutStyle {
                        padding: Edges {
                            right: Length::Points(36.0),
                            ..Edges::all(Length::Points(0.0))
                        },
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .child(text(
                    title,
                    luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
                )),
        )
        .child(child);
    let card = ProximityRimCard::new(palette, body)
        .shared_layout_key(key)
        .on_inspect(move || owner.open_flip(key, title))
        .view()
        .semantics(NodeSemantics::new(SemanticRole::Region, key))
        .on_binding(move |id, sender| {
            oxiview::effect(move || {
                if open.get()? && source.get()? == key {
                    sender
                        .update(id, move |tree| tree.capture_shared_layout(id).map(|_| ()))
                        .map_err(|e| oxiview::ReactiveError::User(e.to_string()))?;
                }
                Ok(())
            })
            .map_err(to_ui_err)?;
            Ok(())
        });
    node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                align_items: Alignment::Stretch,
                flex_grow: 1.0,
                flex_basis: Length::Points(basis),
                min_width: Length::Points(0.0),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(card)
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
            LuminousSegmentOption::new("all", "All 9"),
            LuminousSegmentOption::new("rim", "Light"),
            LuminousSegmentOption::new("morph", "Materials"),
            LuminousSegmentOption::new("beam", "Signals"),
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
            "Optics and motion",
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
    let mut cards: Vec<View> = Vec::with_capacity(9);
    if category == 0 || category == 1 {
        let border_lab = BorderTrailLab::new(palette)
            .map_err(to_ui_err)?
            .live_stream(state.border_playback.enabled);
        *state.handles.border_lab.borrow_mut() = Some(border_lab.handle());
        cards.push(matrix_card(
            palette,
            "01 · Comet border",
            state.border_playback.track(border_lab.view()),
        ));
        cards.push(matrix_card(
            palette,
            "02 · Shared cursor glow",
            CursorGlowingGrid::new(palette).view(),
        ));
    }
    if category == 0 || category == 2 {
        let island = DynamicStatusIsland::new(palette);
        *state.handles.island.borrow_mut() = Some(island.handle());
        cards.push(matrix_card(palette, "03 · Dynamic status", island.view()));
        let blur = ProgressiveBlurScroll::new(palette);
        *state.handles.progressive_blur.borrow_mut() = Some(blur.handle());
        cards.push(matrix_card(palette, "04 · Progressive blur", blur.view()));
    }
    if category == 0 || category == 1 {
        let lamp = PrismLampHeader::new(palette);
        *state.handles.prism_lamp.borrow_mut() = Some(lamp.handle());
        cards.push(matrix_card(palette, "05 · Prism lamp", lamp.view()));
    }
    if category == 0 || category == 3 {
        let beam = AnimatedBeamHub::new(palette, state.beam_playback.enabled);
        *state.handles.beam_hub.borrow_mut() = Some(beam.handle());
        cards.push(matrix_card(
            palette,
            "06 · Signal routing",
            state.beam_playback.track(beam.view()),
        ));
        let scramble = TextScrambleLab::new(palette);
        *state.handles.scramble_lab.borrow_mut() = Some(scramble.handle());
        cards.push(matrix_card(
            palette,
            "07 · Text transitions",
            scramble.view(),
        ));
    }
    if category == 0 || category == 2 {
        cards.push(matrix_card(
            palette,
            "08 · Hover tilt and multi-plane parallax",
            motion_samples(palette),
        ));
        let studio = ClearGlassStudio::new(palette)
            .map_err(to_ui_err)?
            .min_height(560.0);
        *state.handles.clear_glass.borrow_mut() = Some(studio.handle());
        cards.push(matrix_full_width_card(
            palette,
            "09 · Clear Glass Studio",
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

fn motion_samples(palette: LuminousPalette) -> View {
    let content = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                justify_content: ContentAlignment::Center,
                width: Length::Points(160.0),
                height: Length::Points(100.0),
                row_gap: Length::Points(8.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            "TILT",
            luminous_text_style(LuminousTypeRole::MonoMeta, palette.cyan),
        ))
        .child(text(
            "Hover near a corner",
            luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
        ))
        .child(text(
            "Move away to reset.",
            luminous_text_style(LuminousTypeRole::Body, palette.text_secondary),
        ));
    let sample = ProximityRimCard::new(palette, content)
        .tilt(true)
        .view()
        .semantics(NodeSemantics::new(
            SemanticRole::Region,
            "Hover tilt sample",
        ));

    node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Length::Points(16.0),
                row_gap: Length::Points(16.0),
                padding: Edges::all(Length::Points(8.0)),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(sample)
        .child(MultiPlaneParallaxCard::new(palette).view())
}

fn matrix_card(palette: LuminousPalette, title: &str, child: View) -> View {
    let body = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                flex_grow: 1.0,
                row_gap: Length::Points(16.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            title,
            luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
        ))
        .child(
            node()
                .style(Style {
                    layout: LayoutStyle {
                        flex_grow: 1.,
                        flex_direction: FlexDirection::Column,
                        justify_content: ContentAlignment::Center,
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .child(child),
        );

    node()
        .style(Style {
            layout: LayoutStyle {
                flex_grow: 1.0,
                flex_direction: FlexDirection::Column,
                flex_basis: Length::Points(680.0),
                min_width: Length::Points(0.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(ProximityRimCard::new(palette, body).view().style_patch(
            oxiview::style::StylePatch {
                layout: oxiview::style::LayoutPatch {
                    flex_grow: Some(1.),
                    ..Default::default()
                },
                ..Default::default()
            },
        ))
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
                flex_direction: FlexDirection::Column,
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
                    bottom: Length::Points(20.0),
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
                    "Clear Glass Studio",
                    luminous_text_style(LuminousTypeRole::SectionTitle, palette.text_primary),
                ))
                .child(
                    StatusCapsule::new(palette, "Frosted and clear materials")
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

    let model = state.clone();
    let selected = flip_key.clone();
    let flip_dialog =
        FlipMorphDialog::new(
            palette,
            state.flip_open,
            flip_title,
            move || match selected.as_str() {
                "bento-dag" => {
                    let dag = SignalPulseDag::new(palette, model.dag_query);
                    *model.handles.inspector_dag.borrow_mut() = Some(dag.handle());
                    Ok(dag.view())
                }
                "bento-oscilloscope" => Ok(SpringOscilloscope::with_signals(
                    palette,
                    model.profile,
                    model.damping,
                    model.guides,
                )
                .map_err(to_ui_err)?
                .view()),
                _ => {
                    let chart = LuminousTelemetryChart::new(palette, model.live_stream);
                    let inspector = chart.handle();
                    let source = model.handles.telemetry.borrow().clone();
                    Ok(chart.view().on_setup(move |tree, _| {
                        if let Some(chart) = source {
                            let (start, width) = chart.window();
                            inspector.set_window(tree, start, width)?;
                        }
                        Ok(())
                    }))
                }
            },
        )
        .shared_layout_key(flip_key)
        .width(920.0)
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
        })
        .icon(IconName::Sparkles),
        DockItem::new("gallery", "②", "3-Screen Gallery", move || {
            let _ = s2.active_view.set_if_changed(1);
        })
        .icon(IconName::Folder),
        DockItem::new("compare", "③", "Before / After", move || {
            let _ = s3.active_view.set_if_changed(2);
        })
        .icon(IconName::Copy),
        DockItem::new("glass", "🫧", "Clear Glass Studio", move || {
            let _ = s4.active_view.set_if_changed(3);
        })
        .icon(IconName::Eye),
        DockItem::new("odometer", "🎲", "Jitter Metrics", move || {
            s5.jitter_odometers();
        })
        .icon(IconName::Sliders),
        DockItem::new("theme", "◐", "Toggle Dark/Light", move || {
            s6.toggle_appearance();
        })
        .icon(IconName::MoreHorizontal),
        DockItem::new("palette", "⌘K", "Command Palette", move || {
            let open = s7.palette_open.get().unwrap_or(false);
            let _ = s7.palette_open.set(!open);
        })
        .icon(IconName::Command),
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
        LuminousCommandItem::new("view-stage", "Switch to View 1 · Main Stage", move || {
            let _ = s1.active_view.set_if_changed(0);
        })
        .group("Views")
        .shortcut("1"),
        LuminousCommandItem::new("view-gallery", "Switch to View 2 · Gallery", move || {
            let _ = s2.active_view.set_if_changed(1);
        })
        .group("Views")
        .shortcut("2"),
        LuminousCommandItem::new("view-compare", "Switch to View 3 · Compare", move || {
            let _ = s3.active_view.set_if_changed(2);
        })
        .group("Views")
        .shortcut("3"),
        LuminousCommandItem::new(
            "view-clear-glass",
            "Switch to View 4 · Clear Glass Studio",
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
        .shortcut(crate::app::THEME_SHORTCUT),
        LuminousCommandItem::new(
            "toggle-power",
            "Pause or resume simulated stream",
            move || {
                s5.toggle_live_stream();
            },
        )
        .group("Power")
        .shortcut(crate::app::POWER_SHORTCUT),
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
        .group("Inspector"),
    ];

    Ok(
        OpticalCommandPalette::new(palette, state.palette_open, items)
            .map_err(to_ui_err)?
            .view(),
    )
}
