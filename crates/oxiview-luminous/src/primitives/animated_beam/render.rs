//! Fiber geometry, trimmed comet packets, and node styles for [`super::AnimatedBeamHub`].

use crate::oklch::with_alpha;
use crate::palette::LuminousPalette;
use crate::signal_dag::port_curve;
use oxiview_base::{BezierPath, Color, CornerRadii, Point, PointerCursor};
use oxiview_scene::{Brush, Primitive, StrokeStyle};
use oxiview_style::{
    Alignment, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Position, Style,
};

pub(super) const STAGE_HEIGHT: f64 = 248.0;
pub(super) const NODE_W: f64 = 132.0;
pub(super) const NODE_H: f64 = 38.0;
pub(super) const HUB_W: f64 = 136.0;
pub(super) const HUB_H: f64 = 68.0;

pub(super) fn node_positions(width: f64) -> [Point; 7] {
    let inset = 12.0;
    let right = width - NODE_W - inset;
    [
        Point::new(inset, 18.0),
        Point::new(inset, 74.0),
        Point::new(inset, 130.0),
        Point::new(inset, 186.0),
        Point::new((width - HUB_W) * 0.5, 90.0),
        Point::new(right, 62.0),
        Point::new(right, 148.0),
    ]
}

/// Fiber indices: `0..4` connect left platforms -> Hub; `4..6` connect Hub -> right outputs.
pub(super) const FIBER_ENDPOINTS: [(usize, usize); 6] =
    [(0, 4), (1, 4), (2, 4), (3, 4), (4, 5), (4, 6)];

pub(super) fn build_fiber_primitives(
    palette: LuminousPalette,
    positions: &[Point; 7],
    ambient_phase: Option<f64>,
    bursts: &[(usize, f64)],
) -> Vec<Primitive> {
    let mut primitives = Vec::with_capacity(FIBER_ENDPOINTS.len() * 4 + bursts.len() * 2);
    for (fiber_idx, &(src, dst)) in FIBER_ENDPOINTS.iter().enumerate() {
        let start = node_anchor(positions, src, true);
        let end = node_anchor(positions, dst, false);
        let Some(path) = port_curve(start, end) else {
            continue;
        };
        primitives.push(Primitive::StrokePath(
            path.clone(),
            StrokeStyle::new(1.2),
            Brush::Solid(palette.border_strong),
        ));
        let accent = if fiber_idx < 4 {
            palette.cyan
        } else {
            palette.emerald
        };
        if let Some(base_phase) = ambient_phase {
            let phase = (base_phase + (fiber_idx as f64) * 0.17).rem_euclid(1.0);
            push_trimmed_comet(
                &mut primitives,
                &path,
                phase,
                accent,
                palette.incandescent,
                0.16,
            );
        }
        for &(b_fiber, progress) in bursts {
            if b_fiber == fiber_idx {
                push_trimmed_comet(
                    &mut primitives,
                    &path,
                    progress,
                    accent,
                    palette.incandescent,
                    0.24,
                );
            }
        }
    }
    primitives
}

fn push_trimmed_comet(
    out: &mut Vec<Primitive>,
    path: &BezierPath,
    head: f64,
    accent: Color,
    core: Color,
    tail_len: f64,
) {
    let start = (head - tail_len).max(0.0);
    let end = head.clamp(0.02, 1.0);
    if end <= start {
        return;
    }
    out.push(Primitive::StrokePath(
        path.clone(),
        StrokeStyle::round(2.0).with_trim(start, end),
        Brush::Solid(with_alpha(accent, 0.88)),
    ));
    let core_start = (end - 0.045).max(start);
    out.push(Primitive::StrokePath(
        path.clone(),
        StrokeStyle::round(2.4).with_trim(core_start, end),
        Brush::Solid(core),
    ));
}

fn node_anchor(positions: &[Point; 7], idx: usize, is_output: bool) -> Point {
    let pos = positions[idx];
    let (w, h) = if idx == 4 {
        (HUB_W, HUB_H)
    } else {
        (NODE_W, NODE_H)
    };
    let x = if is_output { pos.x() + w } else { pos.x() };
    Point::new(x, pos.y() + h * 0.5)
}

pub(super) fn bus_node_style(
    palette: LuminousPalette,
    pos: Point,
    is_hub: bool,
    flashing: bool,
) -> Style {
    let (w, h) = if is_hub {
        (HUB_W, HUB_H)
    } else {
        (NODE_W, NODE_H)
    };
    let border_color = if flashing {
        palette.cyan
    } else if is_hub {
        palette.iris
    } else {
        palette.border_strong
    };
    Style {
        background: if is_hub {
            palette.obsidian_core
        } else {
            palette.plate
        },
        border_color,
        border_radii: CornerRadii::uniform(if is_hub { 14.0 } else { 10.0 }),
        cursor: Some(PointerCursor::Hand),
        layout: LayoutStyle {
            position: Position::Absolute,
            width: Length::Points(w),
            height: Length::Points(h),
            border_width: Edges::all(if flashing { 1.6 } else { 1.0 }),
            flex_direction: FlexDirection::Column,
            align_items: Alignment::Center,
            justify_content: ContentAlignment::Center,
            row_gap: Length::Points(2.0),
            inset: Edges {
                left: Length::Points(pos.x()),
                top: Length::Points(pos.y()),
                right: Length::Auto,
                bottom: Length::Auto,
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxiview_base::PathCommand;

    #[test]
    fn fiber_paths_match_six_pairs_of_node_ports_at_each_width() {
        for width in [500.0, 640.0, 900.0] {
            let positions = node_positions(width);
            let paths = build_fiber_primitives(LuminousPalette::default(), &positions, None, &[]);
            assert_eq!(paths.len(), FIBER_ENDPOINTS.len());
            for (path, (start, end)) in paths.iter().zip(FIBER_ENDPOINTS) {
                let Primitive::StrokePath(curve, _, _) = path else {
                    panic!("fiber must have a path")
                };
                let [PathCommand::MoveTo(a), PathCommand::CubicTo(_, _, b)] = curve.commands()
                else {
                    panic!("expected one cubic")
                };
                assert_eq!(*a, node_anchor(&positions, start, true));
                assert_eq!(*b, node_anchor(&positions, end, false));
            }
        }
    }
}
