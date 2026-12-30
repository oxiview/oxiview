//! Ordered command lists for 16x16 physical-pixel tiles. Opacity scopes carry
//! the union of their draws, so each tile keeps balanced, ordered group commands.
use super::{Error, PixelSize, count, invalid};
use oxiview_base::{Affine, CornerRadii, Point, Rect};

const EDGE: u32 = 16; // Mirrored in raster.wgsl.

#[derive(Clone, Copy)]
pub(super) struct Bounds([f64; 4]);
impl Bounds {
    pub(super) const EMPTY: Self = Self([
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ]);

    pub(super) fn shape(rect: Rect, outset: f64, transform: Affine) -> Self {
        let [a, b, c, d] = rect.edges();
        let (l, t, r, b) = (
            a.min(c) - outset,
            b.min(d) - outset,
            a.max(c) + outset,
            b.max(d) + outset,
        );
        if l >= r || t >= b {
            return Self::EMPTY;
        }
        let local_magnitude = l.abs().max(t.abs()).max(r.abs()).max(b.abs());
        let mut bounds = Self::EMPTY;
        for (x, y) in [(l, t), (r, t), (l, b), (r, b)] {
            let p = transform.transform_point(Point::new(x, y));
            bounds = bounds.union(Self([p.x(), p.y(), p.x(), p.y()]));
        }
        let Self([l, t, r, b]) = bounds;
        // Include the antialiasing fringe and f32 conversion error. Overflow or
        // poorly conditioned transforms disable culling, preserving coverage.
        let [a, b0, c, d, tx, ty] = transform.coefficients();
        let norm = a.abs().max(b0.abs()).max(c.abs()).max(d.abs());
        let det = (a * d - b0 * c).abs();
        // Include the pre-cancellation terms: large local coordinates translated
        // back into the viewport can still lose precision in the GPU inverse.
        let magnitude = l.abs().max(t.abs()).max(r.abs()).max(b.abs())
            + norm * local_magnitude
            + tx.abs().max(ty.abs());
        let pad = 1.0 + magnitude * 1e-6 * (norm * norm / det).max(1.0);
        if !pad.is_finite() {
            return Self([
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::INFINITY,
            ]);
        }
        Self([l - pad, t - pad, r + pad, b + pad])
    }

    pub(super) fn union(self, other: Self) -> Self {
        let Self([l, t, r, b]) = self;
        let Self([x, y, z, w]) = other;
        Self([l.min(x), t.min(y), r.max(z), b.max(w)])
    }

    pub(super) fn intersect(self, other: Self) -> Self {
        let Self([l, t, r, b]) = self;
        let Self([x, y, z, w]) = other;
        Self([l.max(x), t.max(y), r.min(z), b.min(w)])
    }
}

pub(super) struct Operation {
    pub(super) command: u32,
    pub(super) bounds: Bounds,
    pub(super) interior: Option<Interior>,
}

// A full-coverage tile can blend the solid brush directly, or skip a hollow
// stroke. Keep the original command for the rim, corners and uncertain cases.
pub(super) struct Interior {
    edges: [f64; 4],
    radius: f64,
    fill: Option<u32>,
}

impl Interior {
    pub(super) fn new(
        rect: Rect,
        radii: CornerRadii,
        inset: f64,
        transform: Affine,
        fill: Option<u32>,
    ) -> Option<Self> {
        let [scale, b, c, d, tx, ty] = transform.coefficients();
        if b != 0.0 || c != 0.0 || scale != d || !(1e-6..=1e6).contains(&scale) {
            return None;
        }
        let [l, t, r, bottom] = rect.edges();
        let radius = radii.values().into_iter().map(f64::abs).fold(0.0, f64::max);
        // Keep the shader's local distance calculation well below f32 overflow.
        // Include pre-cancellation terms in the safety margin for the inverse
        // transform, center, half-size and corner arithmetic, plus the AA ramp.
        let magnitude = l
            .abs()
            .max(t.abs())
            .max(r.abs())
            .max(bottom.abs())
            .max(radius);
        if magnitude > 1e18 {
            return None;
        }
        let error = (magnitude * scale + tx.abs().max(ty.abs())) * 16.0 * f64::from(f32::EPSILON);
        let pad = inset * scale + 1.0 + error;
        let edges = [
            l * scale + tx + pad,
            t * scale + ty + pad,
            r * scale + tx - pad,
            bottom * scale + ty - pad,
        ];
        let [left, top, right, bottom] = edges;
        let edge = f64::from(EDGE);
        (right - left >= edge && bottom - top >= edge).then_some(Self {
            edges,
            radius: radius * scale,
            fill,
        })
    }

    fn contains(&self, x: u32, y: u32) -> bool {
        let [l, t, r, b] = self.edges;
        let edge = f64::from(EDGE);
        let x = f64::from(x) * edge;
        let y = f64::from(y) * edge;
        let dx = (x - l).min(r - (x + edge));
        let dy = (y - t).min(b - (y + edge));
        // Either central strip excludes every corner arc, even on a capsule.
        dx.min(dy) >= 0.0 && dx.max(dy) >= self.radius
    }
}

pub(super) fn append(
    words: &mut Vec<u32>,
    operations: &[Operation],
    size: PixelSize,
) -> Result<(), Error> {
    let columns = size.width.div_ceil(EDGE);
    let rows = size.height.div_ceil(EDGE);
    let tile_count = columns.checked_mul(rows).ok_or(Error::InvalidSize(size))? as usize;
    let table_words = tile_count.checked_mul(2).ok_or(Error::InvalidSize(size))?;
    count(
        words
            .len()
            .checked_add(table_words)
            .ok_or(Error::InvalidSize(size))?,
    )?;
    let mut tiles = Vec::new();
    tiles
        .try_reserve_exact(tile_count)
        .map_err(|_| invalid("tile allocation failed"))?;
    tiles.resize_with(tile_count, Vec::new);
    for operation in operations {
        let Bounds([l, t, r, b]) = operation.bounds;
        if l >= r || t >= b {
            continue;
        }
        let x0 = (l.max(0.0) / f64::from(EDGE))
            .floor()
            .min(f64::from(columns)) as u32;
        let y0 = (t.max(0.0) / f64::from(EDGE)).floor().min(f64::from(rows)) as u32;
        let x1 = (r.max(0.0) / f64::from(EDGE))
            .ceil()
            .min(f64::from(columns)) as u32;
        let y1 = (b.max(0.0) / f64::from(EDGE)).ceil().min(f64::from(rows)) as u32;
        for y in y0..y1 {
            for x in x0..x1 {
                let command = match &operation.interior {
                    Some(inside) if inside.contains(x, y) => {
                        let Some(fill) = inside.fill else { continue };
                        fill
                    }
                    _ => operation.command,
                };
                tiles
                    .get_mut((y * columns + x) as usize)
                    .ok_or_else(|| invalid("invalid tile"))?
                    .push(command);
            }
        }
    }
    let total = tiles
        .iter()
        .try_fold(words.len() + table_words, |n, tile| {
            n.checked_add(tile.len())
        })
        .ok_or_else(|| invalid("tile lists exceed address space"))?;
    count(total)?;
    words
        .try_reserve_exact(total - words.len())
        .map_err(|_| invalid("tile allocation failed"))?;
    let mut cursor = words.len() + table_words;
    for tile in &tiles {
        words.extend([count(cursor)?, count(tile.len())?]);
        cursor += tile.len();
    }
    for tile in tiles {
        words.extend(tile);
    }
    Ok(())
}
