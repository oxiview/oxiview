//! Border, clip, and hit-test geometry shared by painting.

use super::super::theme::PositionedFocusRing;
use super::UiError;
use oxiview_base::{CornerRadii, Point, Rect};
use oxiview_scene::{Brush, NodeId as SceneNodeId, NodeKind, Primitive, Scene};

pub(super) fn focus_ring_shape(
    rect: Rect,
    radii: CornerRadii,
    PositionedFocusRing { ring, offset }: PositionedFocusRing,
) -> Option<Primitive> {
    if rect.size().width() <= 0.0 || rect.size().height() <= 0.0 {
        return None;
    }
    let edge = inset(rect, -offset);
    let size = edge.size();
    let width = ring.width.min(size.width() / 2.0).min(size.height() / 2.0);
    (width > 0.0).then(|| {
        let center = if offset > 0.0 {
            -width / 2.0
        } else {
            width / 2.0
        };
        Primitive::Stroke(
            inset(edge, center),
            reduce_radii(radii, center - offset),
            width,
            Brush::Solid(ring.color),
        )
    })
}

pub(super) fn padding_box(rect: Rect, radii: CornerRadii, width: f64) -> (Rect, CornerRadii) {
    let inner = inset(rect, width);
    (inner, normalized_radii(inner, reduce_radii(radii, width)))
}

pub(super) fn append(
    scene: &mut Scene,
    parent: SceneNodeId,
    kind: NodeKind,
) -> Result<SceneNodeId, UiError> {
    let index = scene.children(Some(parent))?.len();
    Ok(scene.insert(Some(parent), index, kind)?)
}
pub(super) fn inset(rect: Rect, width: f64) -> Rect {
    let [left, top, right, bottom] = rect.edges();
    let horizontal = width.min((right - left).max(0.0) / 2.0);
    let vertical = width.min((bottom - top).max(0.0) / 2.0);
    Rect::new(
        left + horizontal,
        top + vertical,
        right - horizontal,
        bottom - vertical,
    )
}
pub(super) fn reduce_radii(radii: CornerRadii, value: f64) -> CornerRadii {
    let [a, b, c, d] = radii.values().map(|radius| (radius - value).max(0.0));
    CornerRadii::new(a, b, c, d)
}
pub(super) fn normalized_radii(rect: Rect, radii: CornerRadii) -> CornerRadii {
    let [a, b, c, d] = radii.values();
    let width = rect.size().width().max(0.0);
    let height = rect.size().height().max(0.0);
    let mut factor: f64 = 1.0;
    for (length, sum) in [
        (width, a + b),
        (height, b + c),
        (width, c + d),
        (height, d + a),
    ] {
        if sum > 0.0 {
            factor = factor.min(length / sum);
        }
    }
    CornerRadii::new(a * factor, b * factor, c * factor, d * factor)
}
pub(super) fn rounded_contains(rect: Rect, radii: CornerRadii, point: Point) -> bool {
    let [left, top, right, bottom] = rect.edges();
    let x = point.x();
    let y = point.y();
    if x < left || x >= right || y < top || y >= bottom {
        return false;
    }
    let [tl, tr, br, bl] = radii.values();
    for (cx, cy, radius, in_corner) in [
        (left + tl, top + tl, tl, x < left + tl && y < top + tl),
        (right - tr, top + tr, tr, x > right - tr && y < top + tr),
        (
            right - br,
            bottom - br,
            br,
            x > right - br && y > bottom - br,
        ),
        (left + bl, bottom - bl, bl, x < left + bl && y > bottom - bl),
    ] {
        if in_corner && radius > 0.0 && (x - cx).powi(2) + (y - cy).powi(2) > radius.powi(2) {
            return false;
        }
    }
    true
}
