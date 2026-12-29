//! Top frosted studio bar, View ① Main Stage, 9-Case Matrix, and floating overlays.

mod chrome;
mod grid;
mod hero;
mod inspector;
mod timeline;

use chrome::{bottom_optical_dock, command_palette_modal, top_studio_bar};
use grid::{primary_bento_row, primitives_matrix_section};
use hero::hero_shell;
use inspector::stage_overlays;
use timeline::stagger;

use crate::app::{StudioState, reactive_col, reactive_slot, to_ui_err};
use crate::gallery_view;
use oxiview::input::{NodeSemantics, SemanticRole};
use oxiview::luminous::{
    AnimatedBeamHub, BlurTextHeadline, BorderTrailLab, ButtonVariant, ClearGlassStudio,
    CursorGlowingGrid, DockItem, DualSpeedSegmented, DynamicStatusIsland, FlipMorphDialog,
    LuminousAppearance, LuminousButton, LuminousCommandItem, LuminousLanguage, LuminousPalette,
    LuminousScrollArea, LuminousSegmentOption, LuminousTelemetryChart, LuminousTypeRole,
    MultiPlaneParallaxCard, OpticalCommandPalette, OpticalDock, PrismLampHeader,
    ProgressiveBlurScroll, ProximityRimCard, RollingOdometer, SignalPulseDag, SpringOscilloscope,
    StatusCapsule, StatusTone, TextScrambleLab, luminous_text_style,
};
use oxiview::style::{
    Alignment, BoxShadow, ContentAlignment, Edges, FlexDirection, FlexWrap, LayoutStyle, Length,
    Overflow, Position, Style,
};
use oxiview::style::{Display, GridPlacement, TrackBreadth, TrackSize};
use oxiview::text::TextStyle;
use oxiview::{
    BackgroundGradient, Color, CornerRadii, GradientStop, Slider, UiError, View, node, text,
};

fn label(role: LuminousTypeRole, color: Color, size: f64, height: f64) -> TextStyle {
    TextStyle {
        font_size: size,
        line_height: height / size,
        ..luminous_text_style(role, color)
    }
}

fn row(gap: f64) -> Style {
    Style {
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Center,
            column_gap: Length::Points(gap),
            ..Default::default()
        },
        ..Style::default()
    }
}

fn column(gap: f64) -> Style {
    Style {
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            row_gap: Length::Points(gap),
            ..Default::default()
        },
        ..Style::default()
    }
}

fn soft_shadow(
    palette: LuminousPalette,
    y: f64,
    blur: f64,
    spread: f64,
    alpha: u8,
) -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            color: palette.catchlight,
            offset_x: 0.0,
            offset_y: 1.0,
            blur: 0.0,
            spread: 0.0,
            inset: true,
        },
        BoxShadow {
            color: Color::from_rgba8(0, 0, 0, alpha),
            offset_x: 0.0,
            offset_y: y,
            blur,
            spread,
            inset: false,
        },
    ]
}

fn tracks(count: usize) -> Vec<TrackSize> {
    vec![TrackSize::MinMax(TrackBreadth::Points(0.0), TrackBreadth::Fr(1.0)); count]
}

/// Builds the complete root view: top studio bar, active view switcher, and overlays.
pub(crate) fn root_view(state: StudioState) -> Result<View, UiError> {
    let app_signal = state.appearance;
    let language = state.language;
    let hue_signal = state.accent_hue;
    let view_signal = state.active_view;
    let live_signal = state.live_stream;
    let rm_signal = state.reduced_motion;
    let flip_key_sig = state.flip_key;

    let compact = state.compact;
    let bar_state = state.clone();
    let header = reactive_col(
        false,
        move || {
            Ok((
                app_signal.get()?,
                live_signal.get()?,
                rm_signal.get()?,
                compact.get()?,
                language.get()?,
            ))
        },
        move |_| top_studio_bar(&bar_state),
    );

    let body_state = state.clone();
    let body = reactive_col(
        true,
        move || Ok((app_signal.get()?, view_signal.get()?, language.get()?)),
        move |(_, active, _)| {
            let pal = body_state.palette();
            match active {
                1 => gallery_view::view(&body_state, pal),
                2 => clear_glass_studio_view(&body_state, pal),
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
        move || Ok((app_signal.get()?, flip_key_sig.get()?, language.get()?)),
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
                    left: Length::Points(22.0),
                    right: Length::Points(33.0),
                    top: Length::Points(18.0),
                    bottom: Length::Points(96.0),
                },
                row_gap: Length::Points(18.0),
                max_width: Length::Points(1480.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(hero)
        .child(bento)
        .child(matrix);
    let stack = node()
        .style(Style {
            layout: LayoutStyle {
                justify_content: ContentAlignment::Center,
                width: Length::Percent(1.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(stack);

    let scroll = LuminousScrollArea::new(palette);
    let scroller = scroll.vertical("Main stage scroll", stack);
    let viewport = state.handles.viewport.clone();
    Ok(node()
        .on_mount(move |_| viewport.set(scroll.viewport_node()))
        .style(Style {
            layout: LayoutStyle {
                flex_grow: 1.0,
                width: Length::Percent(1.0),
                height: Length::Percent(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(scroller))
}

fn motion_samples(palette: LuminousPalette, lang: LuminousLanguage) -> View {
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
            lang.text("TILT", "倾斜"),
            luminous_text_style(LuminousTypeRole::MonoMeta, palette.cyan),
        ))
        .child(text(
            lang.text("Hover near a corner", "靠近卡片一角"),
            luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
        ))
        .child(text(
            lang.text("Move away to reset.", "移出后自动复位。"),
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
        .child(MultiPlaneParallaxCard::new(palette).language(lang).view())
}

fn glass(
    state: &StudioState,
    palette: LuminousPalette,
    height: f64,
) -> Result<ClearGlassStudio, UiError> {
    let mut studio = ClearGlassStudio::new(palette)
        .map_err(to_ui_err)?
        .min_height(height)
        .language(state.lang());
    {
        let previous = state.handles.clear_glass.borrow();
        if let Some(handle) = previous.as_ref() {
            studio = studio.restore_state(handle);
        }
        if state.interactive {
            studio = studio.prewarm_scenery(previous.as_ref());
        }
    }
    *state.handles.clear_glass.borrow_mut() = Some(studio.handle());
    Ok(studio)
}

fn clear_glass_studio_view(state: &StudioState, palette: LuminousPalette) -> Result<View, UiError> {
    let lang = state.lang();
    let studio = glass(state, palette, 710.)?;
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
                    lang.text("Clear Glass Studio", "玻璃工作台"),
                    luminous_text_style(LuminousTypeRole::SectionTitle, palette.text_primary),
                ))
                .child(
                    StatusCapsule::new(
                        palette,
                        lang.text("Frosted and clear materials", "磨砂与清透玻璃"),
                    )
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
