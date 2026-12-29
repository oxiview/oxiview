//! Styles and specimen painting for [`super::BorderTrailLab`].

use super::SpecimenNodes;
use crate::LuminousLanguage;
use crate::comet::{CometBorderTrail, CometFrame, CometTrailOptions};
use crate::controls::{DualSpeedSegmented, LuminousSegmentOption};
use crate::palette::{LuminousPalette, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii, Point, Rect};
use oxiview_core::{UiError, UiTree, View, node, text};
use oxiview_reactive::Signal;
use oxiview_style::{Alignment, Edges, FlexDirection, LayoutStyle, Length, Position, Style};
use oxiview_widgets::Slider;

pub(super) fn build_mode_segmented(
    palette: LuminousPalette,
    mode_signal: Signal<usize>,
    lang: LuminousLanguage,
) -> View {
    let options = vec![
        LuminousSegmentOption::new("single", lang.text("Comet", "白炽彗星")),
        LuminousSegmentOption::new("dual", lang.text("Twin fibers", "双光纤")),
        LuminousSegmentOption::new("oneshot", lang.text("Pulse", "单圈脉冲")),
        LuminousSegmentOption::new("polar", lang.text("Conic", "锥形渐变")),
    ];
    compact_selector(
        palette,
        lang.text("Comet Mode", "彗星模式"),
        mode_signal,
        options,
    )
}

pub(super) fn build_preset_segmented(
    palette: LuminousPalette,
    preset_signal: Signal<usize>,
    lang: LuminousLanguage,
) -> View {
    let options = vec![
        LuminousSegmentOption::new("subtle", lang.text("Subtle", "柔和")),
        LuminousSegmentOption::new("standard", lang.text("Standard", "标准")),
        LuminousSegmentOption::new("showcase", lang.text("Showcase", "展示")),
    ];
    compact_selector(
        palette,
        lang.text("Trail intensity", "光迹强度"),
        preset_signal,
        options,
    )
}

fn compact_selector(
    palette: LuminousPalette,
    label: &'static str,
    selected: Signal<usize>,
    options: Vec<LuminousSegmentOption>,
) -> View {
    match DualSpeedSegmented::new(palette, label, selected, options) {
        Ok(seg) => seg.compact().view(),
        Err(_) => node(),
    }
}

pub(super) fn build_sliders_row(
    palette: LuminousPalette,
    tail_signal: Signal<f64>,
    period_signal: Signal<f64>,
    lang: LuminousLanguage,
) -> View {
    let caption = |title: &str| {
        text(
            title,
            luminous_text_style(LuminousTypeRole::ControlLabel, palette.text_secondary),
        )
        .style(Style {
            layout: LayoutStyle {
                width: Length::Points(36.),
                flex_shrink: 0.,
                ..Default::default()
            },
            ..Default::default()
        })
    };
    let tail_slider = node()
        .style(slider_box_style())
        .child(caption(lang.text("Tail", "尾迹")))
        .child(
            Slider::new(tail_signal, 0.07..=0.28)
                .step(0.005)
                .label(lang.text("Tail Fraction", "尾迹比例"))
                .view(),
        );

    let period_slider = node()
        .style(slider_box_style())
        .child(caption(lang.text("Cycle", "周期")))
        .child(
            Slider::new(period_signal, 1.6..=6.5)
                .step(0.1)
                .label(lang.text("Cycle Period", "运行周期"))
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
    frame: CometFrame,
    options: &CometTrailOptions,
    nodes: SpecimenNodes,
) -> Result<(), UiError> {
    let (Some(root), Some(stroke)) = (nodes.root, nodes.stroke) else {
        return Ok(());
    };
    if !tree.contains(root) || !tree.contains(stroke) {
        return Ok(());
    }
    let size = tree.layout_bounds(root)?.size();
    if size.width() <= 1. || size.height() <= 1. {
        return Ok(());
    }
    let rect = Rect::from_origin_size(Point::new(0., 0.), size);
    let primitives = CometBorderTrail::primitives(rect, frame, options, &palette)
        .map_err(|e| UiError::View(e.to_string()))?;
    tree.set_content(stroke, primitives)
}

pub(super) fn lab_root_style(palette: LuminousPalette) -> Style {
    Style {
        background: palette.plate,
        border_radii: CornerRadii::uniform(14.0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            row_gap: Length::Points(12.0),
            min_width: Length::Points(0.),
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
