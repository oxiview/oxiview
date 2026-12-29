//! Styles and specimen painting for [`super::BorderTrailLab`].

use crate::comet::{CometTrailOptions, comet_primitives, point_on_rounded_rect};
use crate::controls::{DualSpeedSegmented, LuminousSegmentOption};
use crate::palette::{LuminousPalette, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii, Point, Rect};
use oxiview_core::{NodeId, UiError, UiTree, View, node, text};
use oxiview_reactive::Signal;
use oxiview_style::{Alignment, Edges, FlexDirection, LayoutStyle, Length, Position, Style};
use oxiview_widgets::Slider;

pub(super) fn build_mode_segmented(palette: LuminousPalette, mode_signal: Signal<usize>) -> View {
    let options = vec![
        LuminousSegmentOption::new("single", "白炽单彗星"),
        LuminousSegmentOption::new("dual", "双极光纤"),
        LuminousSegmentOption::new("oneshot", "单圈脉冲"),
        LuminousSegmentOption::new("polar", "旧 Conic 对比"),
    ];
    match DualSpeedSegmented::new(palette, "Comet Mode", mode_signal, options) {
        Ok(seg) => seg.compact().view(),
        Err(_) => node(),
    }
}

pub(super) fn build_sliders_row(
    palette: LuminousPalette,
    tail_signal: Signal<f64>,
    period_signal: Signal<f64>,
) -> View {
    let caption = |title: &str| {
        text(
            title,
            luminous_text_style(LuminousTypeRole::ControlLabel, palette.text_secondary),
        )
        .style(Style {
            layout: LayoutStyle {
                width: Length::Points(30.),
                flex_shrink: 0.,
                ..Default::default()
            },
            ..Default::default()
        })
    };
    let tail_slider = node()
        .style(slider_box_style())
        .child(caption("尾迹"))
        .child(
            Slider::new(tail_signal, 0.07..=0.28)
                .step(0.005)
                .label("Tail Fraction")
                .view(),
        );

    let period_slider = node()
        .style(slider_box_style())
        .child(caption("周期"))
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
        crate::comet::place_halation(tree, orb, head)?;
    }
    Ok(())
}

pub(super) fn lab_root_style(palette: LuminousPalette) -> Style {
    Style {
        background: palette.plate,

        border_radii: CornerRadii::uniform(14.0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            row_gap: Length::Points(16.0),

            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn slider_box_style() -> Style {
    Style {
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            column_gap: Length::Points(6.0),
            align_items: Alignment::Center,
            flex_basis: Length::Points(0.),
            flex_grow: 1.,
            min_width: Length::Points(0.),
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
