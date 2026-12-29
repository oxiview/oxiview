//! Trace primitive rendering and layout styles for [`super::SpringOscilloscope`].

use crate::oklch::with_alpha;
use crate::palette::LuminousPalette;
use oxiview_base::{BezierPath, Color, CornerRadii, PathCommand, Point, Size};
use oxiview_scene::{Brush, ColorStop, FillRule, Primitive, StrokeDash, StrokeStyle};
use oxiview_style::{
    Alignment, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Overflow, Position,
    Style,
};
use std::collections::VecDeque;

pub(super) const CANVAS_HEIGHT: f64 = 92.0;
pub(super) const MAX_DISPLACEMENT_PX: f64 = 240.0;

pub(super) fn build_trace_primitives(
    size: Size,
    samples: &VecDeque<f64>,
    target_px: f64,
    palette: LuminousPalette,
    guides: bool,
) -> Vec<Primitive> {
    let w = size.width().max(1.0);
    let h = size.height().max(1.0);
    let pad_x = 1.0;
    let pad_y = 14.0;
    let plot_w = (w - pad_x * 2.0).max(1.0);
    let plot_h = (h - pad_y * 2.0).max(1.0);
    let baseline_y = pad_y + plot_h;
    let map_y = |val: f64| -> f64 {
        let norm = (val / MAX_DISPLACEMENT_PX).clamp(-0.15, 1.15);
        pad_y + plot_h * (1.0 - norm)
    };

    let mut prims = Vec::with_capacity(6);
    let target_y = map_y(target_px);
    if guides {
        {
            let x = h * 0.5;
            if let Ok(axis) = BezierPath::new(vec![
                PathCommand::MoveTo(Point::new(pad_x, x)),
                PathCommand::LineTo(Point::new(w - pad_x, x)),
            ]) {
                prims.push(Primitive::StrokePath(
                    axis,
                    StrokeStyle::new(1.),
                    Brush::Solid(palette.border_hairline),
                ));
            }
        }
    }
    if guides
        && let Ok(ref_line) = BezierPath::new(vec![
            PathCommand::MoveTo(Point::new(pad_x, target_y)),
            PathCommand::LineTo(Point::new(pad_x + plot_w, target_y)),
        ])
    {
        prims.push(Primitive::StrokePath(
            ref_line,
            StrokeStyle::new(1.0).with_dash(StrokeDash::binary(4.0, 4.0)),
            Brush::Solid(with_alpha(palette.border_strong, 0.3)),
        ));
    }

    if samples.len() >= 2 {
        let denom = (samples.len() - 1) as f64;
        let pts: Vec<Point> = samples
            .iter()
            .enumerate()
            .map(|(i, &v)| Point::new(pad_x + (i as f64 / denom) * plot_w, map_y(v)))
            .collect();
        let mut line_cmds = Vec::with_capacity(pts.len());
        let mut area_cmds = Vec::with_capacity(pts.len() + 3);
        line_cmds.push(PathCommand::MoveTo(pts[0]));
        area_cmds.push(PathCommand::MoveTo(Point::new(pts[0].x(), baseline_y)));
        area_cmds.push(PathCommand::LineTo(pts[0]));
        for &pt in &pts[1..] {
            line_cmds.push(PathCommand::LineTo(pt));
            area_cmds.push(PathCommand::LineTo(pt));
        }
        if let Some(&last) = pts.last() {
            area_cmds.push(PathCommand::LineTo(Point::new(last.x(), baseline_y)));
            area_cmds.push(PathCommand::Close);
            if let Ok(area) = BezierPath::new(area_cmds) {
                let grad = Brush::LinearGradient(
                    Point::new(0.0, pad_y),
                    Point::new(0.0, baseline_y),
                    vec![
                        ColorStop {
                            position: 0.0,
                            color: with_alpha(palette.iris, 0.05),
                        },
                        ColorStop {
                            position: 1.0,
                            color: with_alpha(palette.iris, 0.0),
                        },
                    ],
                );
                prims.push(Primitive::FillPath(area, FillRule::NonZero, grad));
            }
            if let Ok(line) = BezierPath::new(line_cmds) {
                prims.push(Primitive::StrokePath(
                    line,
                    StrokeStyle::round(2.2),
                    Brush::Solid(palette.iris),
                ));
            }
        }
    }
    prims
}

pub(super) fn root_style() -> Style {
    Style {
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            row_gap: Length::Points(12.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn header_row_style() -> Style {
    Style {
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Center,
            justify_content: ContentAlignment::SpaceBetween,
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn well_style(palette: LuminousPalette) -> Style {
    Style {
        background: palette.well,
        border_color: palette.border_hairline,
        border_radii: CornerRadii::uniform(10.0),
        overflow: Overflow::Clip,
        layout: LayoutStyle {
            position: Position::Relative,
            flex_direction: FlexDirection::Column,
            row_gap: Length::Points(6.),
            padding: Edges::all(Length::Points(10.)),
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn canvas_style() -> Style {
    Style {
        layout: LayoutStyle {
            height: Length::Points(CANVAS_HEIGHT),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub(super) fn controls_row_style(palette: LuminousPalette) -> Style {
    let mut style = well_style(palette);
    style.layout.flex_direction = FlexDirection::Row;
    style.layout.align_items = Alignment::Center;
    style.layout.column_gap = Length::Points(14.);
    style.layout.flex_wrap = oxiview_style::FlexWrap::Wrap;
    style
}

pub(super) fn switch_group_style() -> Style {
    Style {
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Center,
            column_gap: Length::Points(8.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}
