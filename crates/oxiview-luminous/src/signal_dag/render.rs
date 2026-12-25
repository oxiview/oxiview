//! Cubic Bézier wire geometry, dot-grid stage rendering, multi-hop light packet
//! primitives, and [`OpticalLoupe`] magnification math for [`super::SignalPulseDag`].

use crate::oklch::with_alpha;
use crate::palette::LuminousPalette;
use oxiview_base::{Affine, BezierPath, CornerRadii, PathCommand, Point, Rect, Size};
use oxiview_scene::{Brush, Primitive, StrokeStyle};

/// Width of each draggable DAG node card in logical points.
pub(super) const CARD_WIDTH: f64 = 160.0;

/// Height of each draggable DAG node card in logical points.
pub(super) const CARD_HEIGHT: f64 = 88.0;

/// Default height of the dot-grid DAG stage in logical points.
pub(super) const STAGE_HEIGHT: f64 = 276.0;

/// Diameter of the circular [`OpticalLoupe`] lens in logical points.
pub(super) const LOUPE_DIAMETER: f64 = 108.0;

/// Magnification factor of [`OpticalLoupe`].
pub const LOUPE_MAGNIFICATION: f64 = 2.5;

const DOT_SPACING: f64 = 20.0;

/// Identifier of the 4 reactive nodes inside [`super::SignalPulseDag`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DagNodeId {
    /// Upstream `Signal<Query>` node hosting a live `TextField`.
    Query = 0,
    /// Derived `Memo<Filtered>` node reporting filtered match count.
    Memo = 1,
    /// Optical compositing stage (`OpticalGlassPass`).
    GlassPass = 2,
    /// Downstream virtualized table consumer (`VirtualTable`).
    VirtualTable = 3,
}

impl DagNodeId {
    /// All four DAG nodes in topological propagation order (`A -> B -> C -> D`).
    pub const ALL: [Self; 4] = [Self::Query, Self::Memo, Self::GlassPass, Self::VirtualTable];

    /// Zero-based array index (`0..4`).
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Canonical title rendered in the node card header.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Query => "Signal<Query>",
            Self::Memo => "Memo<Filtered>",
            Self::GlassPass => "OpticalGlassPass",
            Self::VirtualTable => "VirtualTable",
        }
    }
}

/// Snapshot of a single node's geometry and flash state inside [`super::SignalPulseDag`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DagNodeState {
    /// Node identity.
    pub id: DagNodeId,
    /// Top-left position in stage-local logical points.
    pub position: Point,
    /// Arrival flash intensity in `0.0..=1.0`.
    pub flash_intensity: f64,
}

/// Pure optical geometry helper for the `108x108` `2.5x` circular zero-copy vector magnifier.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct OpticalLoupe {
    /// Lens diameter in logical points (`108.0`).
    pub diameter: f64,
    /// Scale factor (`2.5`).
    pub magnification: f64,
}

impl Default for OpticalLoupe {
    fn default() -> Self {
        Self {
            diameter: LOUPE_DIAMETER,
            magnification: LOUPE_MAGNIFICATION,
        }
    }
}

impl OpticalLoupe {
    /// Computes the [`Affine`] transform passed to `UiTree::set_subtree_reference`
    /// so stage-local `focus` maps to the center of the circular lens at `magnification` scale.
    #[must_use]
    pub fn magnification_affine(self, focus: Point) -> Affine {
        let half = self.diameter * 0.5;
        let s = self.magnification;
        let tx = half - s * focus.x();
        let ty = half - s * focus.y();
        Affine::new([s, 0.0, 0.0, s, tx, ty])
    }
}

/// One active light packet traversing edge `edge_index` (`0..3`) at normalized `progress`.
#[derive(Clone, Copy, Debug)]
pub(super) struct ActivePacketSegment {
    pub edge_index: usize,
    pub progress: f64,
}

/// Builds the cubic Bézier wire connecting node `from` (right port) to node `to` (left port).
#[must_use]
pub fn edge_bezier_path(from: Point, to: Point) -> Option<BezierPath> {
    let p0 = Point::new(from.x() + CARD_WIDTH, from.y() + CARD_HEIGHT * 0.5);
    let p1 = Point::new(to.x(), to.y() + CARD_HEIGHT * 0.5);
    let dx = ((p1.x() - p0.x()).abs() * 0.5).max(40.0);
    let c1 = Point::new(p0.x() + dx, p0.y());
    let c2 = Point::new(p1.x() - dx, p1.y());
    BezierPath::new(vec![
        PathCommand::MoveTo(p0),
        PathCommand::CubicTo(c1, c2, p1),
    ])
    .ok()
}

/// Builds dot-grid backdrop primitives for the DAG stage.
pub(super) fn dot_grid_primitives(size: Size, palette: LuminousPalette) -> Vec<Primitive> {
    let w = size.width().max(1.0);
    let h = size.height().max(1.0);
    let cols = ((w / DOT_SPACING).floor() as usize).min(64);
    let rows = ((h / DOT_SPACING).floor() as usize).min(32);
    let mut prims = Vec::with_capacity(cols.saturating_mul(rows));
    let brush = Brush::Solid(palette.grid_dot);
    let radii = CornerRadii::uniform(1.0);
    for r in 0..rows {
        let y = 10.0 + (r as f64) * DOT_SPACING;
        for c in 0..cols {
            let x = 10.0 + (c as f64) * DOT_SPACING;
            prims.push(Primitive::Fill(
                Rect::from_origin_size(Point::new(x, y), Size::new(2.0, 2.0)),
                radii,
                brush.clone(),
            ));
        }
    }
    prims
}

/// Builds the resting cubic Bézier wires and traveling multi-hop pulse packet strokes.
pub(super) fn wire_and_pulse_primitives(
    positions: &[Point; 4],
    packets: &[ActivePacketSegment],
    palette: LuminousPalette,
) -> Vec<Primitive> {
    let edges: [Option<BezierPath>; 3] = [
        edge_bezier_path(positions[0], positions[1]),
        edge_bezier_path(positions[1], positions[2]),
        edge_bezier_path(positions[2], positions[3]),
    ];

    let mut prims = Vec::with_capacity(3 + packets.len() * 3);
    for path in edges.iter().flatten() {
        prims.push(Primitive::StrokePath(
            path.clone(),
            StrokeStyle::round(1.5),
            Brush::Solid(palette.border_strong),
        ));
    }

    for packet in packets {
        let Some(Some(path)) = edges.get(packet.edge_index) else {
            continue;
        };
        let head = packet.progress.clamp(0.0, 1.0);
        let tail_start = (head - 0.24).max(0.0);
        let core_start = (head - 0.08).max(0.0);
        let accent = match packet.edge_index {
            0 => palette.iris,
            1 => palette.cyan,
            _ => palette.emerald,
        };
        if head > tail_start + 1e-4 {
            prims.push(Primitive::StrokePath(
                path.clone(),
                StrokeStyle::round(4.0)
                    .with_trim(tail_start, head)
                    .with_trim_offset(0.0),
                Brush::Solid(with_alpha(accent, 0.35)),
            ));
            prims.push(Primitive::StrokePath(
                path.clone(),
                StrokeStyle::round(2.0)
                    .with_trim(tail_start, head)
                    .with_trim_offset(0.0),
                Brush::Solid(accent),
            ));
        }
        if head > core_start + 1e-4 {
            prims.push(Primitive::StrokePath(
                path.clone(),
                StrokeStyle::round(1.8)
                    .with_trim(core_start, head)
                    .with_trim_offset(0.0),
                Brush::Solid(palette.incandescent),
            ));
        }
    }
    prims
}

/// Computes the simulated filtered row count from the query string and pulse generations.
#[must_use]
pub(super) fn filtered_row_count(query: &str, pulse_hits: usize) -> usize {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return 100_000usize.saturating_sub((pulse_hits % 5) * 128);
    }
    let hash = trimmed.bytes().fold(17usize, |acc, b| {
        acc.wrapping_mul(31).wrapping_add(usize::from(b))
    });
    let base = 120 + (hash % 4_800);
    base.saturating_add(pulse_hits % 17)
}
