//! Border, clip, and hit-test geometry shared by painting.

use super::super::theme::PositionedFocusRing;
use super::UiError;
use oxiview_base::{CornerRadii, PathCommand, Point, Rect};
use oxiview_scene::{Brush, Clip, NodeId as SceneNodeId, NodeKind, Primitive, Scene};
use oxiview_style::Edges;
use oxiview_text::TextSpanBox;

pub(in crate::ui) fn paint_span_box(
    primitives: &mut Vec<Primitive>,
    rect: Rect,
    span: &TextSpanBox,
) {
    let size = rect.size();
    let shortest = size.width().min(size.height());
    if shortest <= 0.0 {
        return;
    }
    let radii = normalized_radii(rect, span.corner_radii);
    if let Some(background) = span.background {
        primitives.push(Primitive::Fill(rect, radii, Brush::Solid(background)));
    }
    if let Some(color) = span.border_color
        && span.border_width > 0.0
    {
        let brush = Brush::Solid(color);
        let half = span.border_width / 2.0;
        // A border that consumes the interior has no centerline to stroke.
        primitives.push(if span.border_width >= shortest / 2.0 {
            Primitive::Fill(rect, radii, brush)
        } else {
            Primitive::Stroke(
                inset(rect, half),
                reduce_radii(radii, half),
                span.border_width,
                brush,
            )
        });
    }
}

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

pub(super) struct PaddingBox {
    pub(super) rect: Rect,
    pub(super) radii: CornerRadii,
    pub(super) outer_clip: Option<(Rect, CornerRadii)>,
}

impl PaddingBox {
    pub(super) fn clips(&self) -> impl Iterator<Item = Clip> {
        self.outer_clip
            .into_iter()
            .chain(std::iter::once((self.rect, self.radii)))
            .map(|(rect, radii)| Clip::RoundedRect(rect, radii))
    }

    pub(super) fn contains(&self, point: Point) -> bool {
        rounded_contains(self.rect, self.radii, point)
            && self
                .outer_clip
                .is_none_or(|(rect, radii)| rounded_contains(rect, radii, point))
    }
}

pub(super) fn padding_box(rect: Rect, radii: CornerRadii, border: Edges<f64>) -> PaddingBox {
    let [left, top, right, bottom] = rect.edges();
    let (left, right) = inset_axis(left, right, border.left, border.right);
    let (top, bottom) = inset_axis(top, bottom, border.top, border.bottom);
    let inner = Rect::new(left, top, right, bottom);
    let [tl, tr, br, bl] = radii.values();
    let reduced = CornerRadii::new(
        (tl - border.left.max(border.top)).max(0.0),
        (tr - border.right.max(border.top)).max(0.0),
        (br - border.right.max(border.bottom)).max(0.0),
        (bl - border.left.max(border.bottom)).max(0.0),
    );
    let normalized = normalized_radii(inner, reduced);
    // Radius normalization on a narrow asymmetric padding box can take its corner
    // outside the border box. Keep the intersection for paint, overflow, and hits.
    let clip_outer = border != Edges::all(border.left) && normalized != reduced;
    PaddingBox {
        rect: inner,
        radii: normalized,
        outer_clip: clip_outer.then_some((rect, radii)),
    }
}

fn inset_axis(start: f64, end: f64, leading: f64, trailing: f64) -> (f64, f64) {
    let length = (end - start).max(0.0);
    if leading == trailing {
        let inset = leading.min(length / 2.0);
        return (start + inset, end - inset);
    }
    let first = start + leading.min(length);
    let last = end - trailing.min(length);
    if first > last {
        // Exhausted opposing borders meet inside the box without reversing its edges.
        let split = first.midpoint(last);
        (split, split)
    } else {
        (first, last)
    }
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

#[derive(Clone, Copy)]
pub(super) enum Winding {
    Clockwise,
    Counterclockwise,
}

pub(super) fn contour(
    commands: &mut Vec<PathCommand>,
    rect: Rect,
    radii: CornerRadii,
    winding: Winding,
) {
    // Tangent control distance from the corner for a quarter-circle cubic.
    const INSET: f64 = 1.0 - 0.552_284_749_830_793_6;
    let p = Point::new;
    let [l, t, r, b] = rect.edges();
    let [tl, tr, br, bl] = radii.values();
    let mut corners = [
        [
            p(l, t + tl),
            p(l, t + INSET * tl),
            p(l + INSET * tl, t),
            p(l + tl, t),
        ],
        [
            p(r - tr, t),
            p(r - INSET * tr, t),
            p(r, t + INSET * tr),
            p(r, t + tr),
        ],
        [
            p(r, b - br),
            p(r, b - INSET * br),
            p(r - INSET * br, b),
            p(r - br, b),
        ],
        [
            p(l + bl, b),
            p(l + INSET * bl, b),
            p(l, b - INSET * bl),
            p(l, b - bl),
        ],
    ];
    if matches!(winding, Winding::Counterclockwise) {
        corners.reverse();
        for corner in &mut corners {
            corner.reverse();
        }
    }
    commands.push(PathCommand::MoveTo(corners[3][3]));
    for [start, first, second, end] in corners {
        commands.push(PathCommand::LineTo(start));
        if start != end {
            commands.push(PathCommand::CubicTo(first, second, end));
        }
    }
    commands.push(PathCommand::Close);
}
