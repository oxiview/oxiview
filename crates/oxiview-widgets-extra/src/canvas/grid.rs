//! Zoom-adaptive grid anchored at the world origin.

use super::Viewport2D;
use oxiview_base::{Color, Rect, Size};
use oxiview_scene::{Brush, Primitive};
use oxiview_style::linear::LinearPalette;

/// Background lattice drawn in local logical points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[must_use]
pub enum CanvasGridStyle {
    /// One dot per lattice intersection.
    #[default]
    Dots,
    /// Continuous axis-aligned lines.
    Lines,
    /// Small cross at each intersection.
    Crosses,
    /// Transparent background.
    None,
}

/// Paints visible grid marks, keeping intervals between 16 and 64 viewport points.
pub fn paint_grid(
    style: CanvasGridStyle,
    viewport: Viewport2D,
    size: Size,
    base_step: f64,
    palette: LinearPalette,
) -> Vec<Primitive> {
    let mut result = Vec::new();
    if style == CanvasGridStyle::None
        || ![size.width(), size.height()]
            .into_iter()
            .all(|n| n.is_finite() && n > 0.)
    {
        return result;
    }
    let raw = base_step * viewport.zoom();
    let step = if raw.is_finite() && raw > 0. {
        let mut s = raw;
        if s < 16. {
            if s < 1e-200 {
                s *= 900_f64.exp2();
            }
            s *= (16. / s).log2().ceil().exp2();
        } else if s > 64. {
            if s > 1e200 {
                s *= (-900_f64).exp2();
            }
            s *= (-(s / 64.).log2().ceil()).exp2();
        }
        if s.is_finite() {
            s.clamp(16., 64.)
        } else {
            24.
        }
    } else {
        24.
    };
    let x0 = viewport.pan().x().rem_euclid(step);
    let y0 = viewport.pan().y().rem_euclid(step);
    let xs = (0..4096)
        .map(|n| x0 + f64::from(n) * step)
        .take_while(|x| *x < size.width());
    let ys = (0..4096)
        .map(|n| y0 + f64::from(n) * step)
        .take_while(|y| *y < size.height());
    let color = palette.border_subtle;
    if style == CanvasGridStyle::Lines {
        for x in xs {
            result.push(fill(Rect::new(x, 0., x + 1., size.height()), color));
        }
        for y in ys {
            result.push(fill(Rect::new(0., y, size.width(), y + 1.), color));
        }
    } else {
        for y in ys {
            for x in xs.clone() {
                if result.len() >= 65536 {
                    return result;
                }
                if style == CanvasGridStyle::Crosses {
                    result.push(fill(Rect::new(x - 2., y, x + 3., y + 1.), color));
                    result.push(fill(Rect::new(x, y - 2., x + 1., y + 3.), color));
                } else {
                    result.push(fill(Rect::new(x, y, x + 1.5, y + 1.5), color));
                }
            }
        }
    }
    result
}
pub(super) fn fill(rect: Rect, color: Color) -> Primitive {
    Primitive::Fill(rect, Default::default(), Brush::Solid(color))
}
