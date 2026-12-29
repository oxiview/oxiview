//! Graphics, comet options, and capsule styles for [`super::DynamicStatusIsland`].

use super::IslandState;
use crate::comet::CometTrailOptions;
use crate::oklch::with_alpha;
use crate::palette::{LuminousAppearance, LuminousPalette};
use oxiview_base::{BezierPath, Color, CornerRadii, PathCommand, Point, Rect, Size};
use oxiview_scene::{Brush, ColorStop, Primitive, StrokeStyle};
use oxiview_style::{
    Alignment, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Overflow, Position,
    Style,
};
use std::f64::consts::TAU;

const SPARKLINE_BARS: [f64; 18] = [
    0.28, 0.34, 0.31, 0.42, 0.48, 0.39, 0.54, 0.62, 0.49, 0.72, 0.66, 0.58, 0.46, 0.52, 0.61, 0.44,
    0.38, 0.33,
];

pub(super) fn comet_options(
    palette: LuminousPalette,
    state: IslandState,
    radius: f64,
) -> CometTrailOptions {
    let base = CometTrailOptions::default().radius(radius);
    match state {
        IslandState::Idle | IslandState::Compiling => base,
        IslandState::Profiler => CometTrailOptions {
            tail_color: Some(palette.iris),
            ..base
        },
        IslandState::Verified => CometTrailOptions {
            tail_color: Some(palette.emerald),
            body_color: Some(palette.emerald),
            ..base
        },
    }
}

pub(super) fn state_copy(
    state: IslandState,
    lang: crate::LuminousLanguage,
) -> (&'static str, &'static str) {
    match state {
        IslandState::Idle => (lang.text("Idle", "空闲"), "0.0 FPS"),
        IslandState::Compiling => (lang.text("Compiling WGSL", "正在编译 WGSL"), "42/128"),
        IslandState::Profiler => (
            lang.text("GPU FRAME PROFILER", "GPU 帧性能分析"),
            "p95 2.18ms",
        ),
        IslandState::Verified => (
            lang.text("✓ Verified", "✓ 已验证"),
            lang.text("0 Drops", "丢帧 0"),
        ),
    }
}

pub(super) fn state_graphic(
    palette: LuminousPalette,
    state: IslandState,
    phase: f64,
) -> Vec<Primitive> {
    match state {
        IslandState::Idle => vec![Primitive::Fill(
            Rect::from_origin_size(Point::new(5.0, 5.0), Size::new(8.0, 8.0)),
            CornerRadii::uniform(4.0),
            Brush::Solid(with_alpha(palette.text_muted, 0.85)),
        )],
        IslandState::Compiling => {
            let mut cmds = Vec::with_capacity(10);
            let cx = 9.0;
            let cy = 9.0;
            let r = 6.5;
            let start = phase * TAU;
            let span = TAU * 0.65;
            let steps = 8usize;
            for i in 0..=steps {
                let a = start + span * (i as f64 / steps as f64);
                let pt = Point::new(cx + r * a.cos(), cy + r * a.sin());
                if i == 0 {
                    cmds.push(PathCommand::MoveTo(pt));
                } else {
                    cmds.push(PathCommand::LineTo(pt));
                }
            }
            if let Ok(path) = BezierPath::new(cmds) {
                vec![Primitive::StrokePath(
                    path,
                    StrokeStyle::round(1.8),
                    Brush::Solid(palette.cyan),
                )]
            } else {
                Vec::new()
            }
        }
        IslandState::Profiler => {
            let mut bars = Vec::with_capacity(SPARKLINE_BARS.len());
            let bar_w = 4.0;
            let gap = 2.0;
            let max_h = 26.0;
            for (idx, &v) in SPARKLINE_BARS.iter().enumerate() {
                let bh = (v * max_h).max(3.0);
                let x = (idx as f64) * (bar_w + gap);
                let y = max_h - bh;
                let rect = Rect::from_origin_size(Point::new(x, y), Size::new(bar_w, bh));
                let brush = Brush::LinearGradient(
                    Point::new(x, y),
                    Point::new(x, max_h),
                    vec![
                        ColorStop {
                            position: 0.0,
                            color: palette.cyan,
                        },
                        ColorStop {
                            position: 1.0,
                            color: with_alpha(palette.iris, 0.55),
                        },
                    ],
                );
                bars.push(Primitive::Fill(rect, CornerRadii::uniform(1.5), brush));
            }
            bars
        }
        IslandState::Verified => vec![Primitive::Fill(
            Rect::from_origin_size(Point::new(4.0, 4.0), Size::new(10.0, 10.0)),
            CornerRadii::uniform(5.0),
            Brush::Solid(palette.emerald),
        )],
    }
}

fn capsule_surface_color(palette: LuminousPalette) -> Color {
    match palette.appearance {
        LuminousAppearance::ObsidianDark => Color::from_rgba8(0x0B, 0x0D, 0x13, 0xFF),
        LuminousAppearance::PorcelainLight => palette.obsidian_core,
    }
}

pub(super) fn capsule_style(palette: LuminousPalette, w: f64, h: f64, r: f64) -> Style {
    Style {
        background: capsule_surface_color(palette),
        border_color: palette.border_hairline,
        border_radii: CornerRadii::uniform(r),
        overflow: Overflow::Clip,
        layout: LayoutStyle {
            position: Position::Relative,
            width: Length::Points(w),
            height: Length::Points(h),
            border_width: Edges::all(1.0),
            padding: Edges {
                top: Length::Points(6.0),
                right: Length::Points(14.0),
                bottom: Length::Points(6.0),
                left: Length::Points(14.0),
            },
            align_items: Alignment::Center,
            justify_content: ContentAlignment::Center,
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn content_style(opacity: f64, blur: f64, state: IslandState) -> Style {
    Style {
        opacity,
        blur,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_direction: if state == IslandState::Profiler {
                FlexDirection::Column
            } else {
                FlexDirection::Row
            },
            align_items: Alignment::Center,
            justify_content: ContentAlignment::Center,
            column_gap: Length::Points(8.0),
            row_gap: Length::Points(4.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn graphic_box_style(width: f64, height: f64) -> Style {
    Style {
        hit_test: false,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            width: Length::Points(width),
            height: Length::Points(height),
            flex_shrink: 0.0,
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
