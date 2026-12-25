//! Styles, specimen painting, and halation builders for [`super::BorderTrailLab`].

use crate::comet::{CometTrailOptions, comet_primitives, point_on_rounded_rect};
use crate::controls::{DualSpeedSegmented, LuminousSegmentOption};
use crate::oklch::with_alpha;
use crate::palette::{LuminousPalette, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii, Point, Rect};
use oxiview_core::{NodeId, UiError, UiTree, View, node, text};
use oxiview_reactive::Signal;
use oxiview_style::{
    Alignment, BackgroundGradient, Edges, FlexDirection, GradientStop, LayoutStyle, Length,
    Position, Style,
};
use oxiview_widgets::Slider;

pub(super) const HALATION_DIAMETER: f64 = 54.0;
const HALATION_BLUR_SIGMA: f64 = 8.0;

pub(super) fn build_mode_segmented(palette: LuminousPalette, mode_signal: Signal<usize>) -> View {
    let options = vec![
        LuminousSegmentOption::new("single", "Single Comet"),
        LuminousSegmentOption::new("dual", "Dual Fiber"),
        LuminousSegmentOption::new("oneshot", "One-Shot"),
        LuminousSegmentOption::new("polar", "Legacy Polar"),
    ];
    match DualSpeedSegmented::new(palette, "Comet Mode", mode_signal, options) {
        Ok(seg) => seg.view(),
        Err(_) => node(),
    }
}

pub(super) fn build_sliders_row(
    palette: LuminousPalette,
    tail_signal: Signal<f64>,
    period_signal: Signal<f64>,
    pulse_button: View,
) -> View {
    let tail_slider = node()
        .style(slider_box_style())
        .child(text(
            "Tail Fraction (0.07–0.28)",
            luminous_text_style(LuminousTypeRole::MonoMeta, palette.text_secondary),
        ))
        .child(
            Slider::new(tail_signal, 0.07..=0.28)
                .step(0.005)
                .label("Tail Fraction")
                .view(),
        );

    let period_slider = node()
        .style(slider_box_style())
        .child(text(
            "Cycle Period (1.6s–6.5s)",
            luminous_text_style(LuminousTypeRole::MonoMeta, palette.text_secondary),
        ))
        .child(
            Slider::new(period_signal, 1.6..=6.5)
                .step(0.1)
                .label("Cycle Period")
                .view(),
        );

    node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                column_gap: Length::Points(16.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(tail_slider)
        .child(period_slider)
        .child(pulse_button)
}

pub(super) fn paint_specimen(
    tree: &mut UiTree,
    palette: LuminousPalette,
    phase: f64,
    options: &CometTrailOptions,
    nodes: (Option<NodeId>, Option<NodeId>, Option<NodeId>, f64),
) -> Result<(), UiError> {
    let (Some(root), stroke_id, hal_id, radius) = nodes else {
        return Ok(());
    };
    if !tree.contains(root) {
        return Ok(());
    }
    let bounds = tree.bounds(root)?;
    let local_rect = Rect::from_origin_size(Point::new(0.0, 0.0), bounds.size());
    if local_rect.size().width() <= 1.0 || local_rect.size().height() <= 1.0 {
        return Ok(());
    }
    if let Some(stroke) = stroke_id
        && tree.contains(stroke)
        && let Ok(primitives) = comet_primitives(local_rect, phase, options, &palette)
    {
        tree.set_content(stroke, primitives)?;
    }
    if let Some(orb) = hal_id
        && tree.contains(orb)
    {
        let head = point_on_rounded_rect(local_rect, radius, phase);
        let origin = Point::new(
            head.x() - HALATION_DIAMETER * 0.5,
            head.y() - HALATION_DIAMETER * 0.5,
        );
        tree.set_style(orb, halation_style(palette, origin))?;
    }
    Ok(())
}

pub(super) fn lab_root_style(palette: LuminousPalette) -> Style {
    Style {
        background: palette.plate,
        border_color: palette.border_hairline,
        border_radii: CornerRadii::uniform(14.0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            row_gap: Length::Points(16.0),
            border_width: Edges::all(1.0),
            padding: Edges::all(Length::Points(18.0)),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn slider_box_style() -> Style {
    Style {
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            row_gap: Length::Points(4.0),
            width: Length::Points(170.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn overlay_fill_style() -> Style {
    Style {
        hit_test: false,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            position: Position::Absolute,
            inset: Edges::all(Length::Points(0.0)),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn halation_style(palette: LuminousPalette, origin: Point) -> Style {
    let half = HALATION_DIAMETER * 0.5;
    let center = Point::new(half, half);
    Style {
        hit_test: false,
        blur: HALATION_BLUR_SIGMA,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        background_gradient: Some(BackgroundGradient::Radial {
            start_center: center,
            start_radius: 0.0,
            end_center: center,
            end_radius: half,
            stops: vec![
                GradientStop {
                    position: 0.0,
                    color: with_alpha(palette.cyan, 0.34),
                },
                GradientStop {
                    position: 0.48,
                    color: with_alpha(palette.iris, 0.16),
                },
                GradientStop {
                    position: 1.0,
                    color: with_alpha(palette.iris, 0.0),
                },
            ],
        }),
        layout: LayoutStyle {
            position: Position::Absolute,
            width: Length::Points(HALATION_DIAMETER),
            height: Length::Points(HALATION_DIAMETER),
            inset: Edges {
                left: Length::Points(origin.x()),
                top: Length::Points(origin.y()),
                right: Length::Auto,
                bottom: Length::Auto,
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}
