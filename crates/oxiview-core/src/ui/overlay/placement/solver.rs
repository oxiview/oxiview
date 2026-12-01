//! Resolves overlay box placement and adjusts it against the viewport edges.

use super::{
    AnchorPlacement, AnchoredPlacement, OverlayPlacement, PointPlacement, ViewportAlign,
    ViewportPlacement,
};
use oxiview_base::{Point, Rect, Size};

/// Clamps `value` into `[lo, hi.max(lo)]` without calling `f64::clamp`.
#[inline]
fn clamp_safe(value: f64, lo: f64, hi: f64) -> f64 {
    let hi = hi.max(lo);
    value.min(hi).max(lo)
}

pub(in crate::ui) fn resolve_placement(
    placement: OverlayPlacement,
    viewport: Size,
    size: Size,
    anchor_rect: Rect,
) -> (Point, Option<AnchorPlacement>) {
    match placement {
        OverlayPlacement::Viewport(cfg) => (resolve_viewport(&cfg, viewport, size), None),
        OverlayPlacement::Anchored(cfg) => {
            let (origin, effective) = resolve_anchored(&cfg, viewport, size, anchor_rect);
            (origin, Some(effective))
        }
        OverlayPlacement::AtPoint(cfg) => {
            let (origin, effective) = resolve_point(&cfg, viewport, size);
            (origin, Some(effective))
        }
    }
}

fn resolve_viewport(cfg: &ViewportPlacement, viewport: Size, size: Size) -> Point {
    let pad = cfg.padding;
    let x = match cfg.horizontal {
        ViewportAlign::Start => pad + cfg.offset.x(),
        ViewportAlign::Center => (viewport.width() - size.width()) * 0.5 + cfg.offset.x(),
        ViewportAlign::End => viewport.width() - pad - size.width() + cfg.offset.x(),
    };
    let y = match cfg.vertical {
        ViewportAlign::Start => pad + cfg.offset.y(),
        ViewportAlign::Center => (viewport.height() - size.height()) * 0.5 + cfg.offset.y(),
        ViewportAlign::End => viewport.height() - pad - size.height() + cfg.offset.y(),
    };
    Point::new(
        clamp_safe(x, pad, viewport.width() - pad - size.width()),
        clamp_safe(y, pad, viewport.height() - pad - size.height()),
    )
}

fn primary_coord(placement: AnchorPlacement, anchor: Rect, size: Size, offset: f64) -> f64 {
    let [ax0, ay0, ax1, ay1] = anchor.edges();
    match placement {
        AnchorPlacement::TopStart | AnchorPlacement::Top | AnchorPlacement::TopEnd => {
            ay0 - offset - size.height()
        }
        AnchorPlacement::BottomStart | AnchorPlacement::Bottom | AnchorPlacement::BottomEnd => {
            ay1 + offset
        }
        AnchorPlacement::LeftStart | AnchorPlacement::Left | AnchorPlacement::LeftEnd => {
            ax0 - offset - size.width()
        }
        AnchorPlacement::RightStart | AnchorPlacement::Right | AnchorPlacement::RightEnd => {
            ax1 + offset
        }
    }
}

fn available_primary(
    placement: AnchorPlacement,
    anchor: Rect,
    viewport: Size,
    offset: f64,
    pad: f64,
) -> f64 {
    let [ax0, ay0, ax1, ay1] = anchor.edges();
    match placement {
        AnchorPlacement::TopStart | AnchorPlacement::Top | AnchorPlacement::TopEnd => {
            (ay0 - offset) - pad
        }
        AnchorPlacement::BottomStart | AnchorPlacement::Bottom | AnchorPlacement::BottomEnd => {
            (viewport.height() - pad) - (ay1 + offset)
        }
        AnchorPlacement::LeftStart | AnchorPlacement::Left | AnchorPlacement::LeftEnd => {
            (ax0 - offset) - pad
        }
        AnchorPlacement::RightStart | AnchorPlacement::Right | AnchorPlacement::RightEnd => {
            (viewport.width() - pad) - (ax1 + offset)
        }
    }
}

fn cross_coord(placement: AnchorPlacement, anchor: Rect, size: Size, cross_offset: f64) -> f64 {
    let [ax0, ay0, ax1, ay1] = anchor.edges();
    let aw = anchor.size().width();
    let ah = anchor.size().height();
    match placement {
        AnchorPlacement::TopStart | AnchorPlacement::BottomStart => ax0 + cross_offset,
        AnchorPlacement::Top | AnchorPlacement::Bottom => {
            ax0 + (aw - size.width()) * 0.5 + cross_offset
        }
        AnchorPlacement::TopEnd | AnchorPlacement::BottomEnd => ax1 - size.width() + cross_offset,
        AnchorPlacement::LeftStart | AnchorPlacement::RightStart => ay0 + cross_offset,
        AnchorPlacement::Left | AnchorPlacement::Right => {
            ay0 + (ah - size.height()) * 0.5 + cross_offset
        }
        AnchorPlacement::LeftEnd | AnchorPlacement::RightEnd => ay1 - size.height() + cross_offset,
    }
}

fn resolve_anchored(
    cfg: &AnchoredPlacement,
    viewport: Size,
    size: Size,
    anchor: Rect,
) -> (Point, AnchorPlacement) {
    let pad = cfg.padding;
    let (vp_primary, item_primary, vp_cross, item_cross) = if cfg.placement.is_vertical() {
        (
            viewport.height(),
            size.height(),
            viewport.width(),
            size.width(),
        )
    } else {
        (
            viewport.width(),
            size.width(),
            viewport.height(),
            size.height(),
        )
    };
    let fits_primary = |pos: f64| pos >= pad && pos + item_primary <= vp_primary - pad;
    let pref_pos = primary_coord(cfg.placement, anchor, size, cfg.offset);
    let mut effective = cfg.placement;
    if cfg.flip && !fits_primary(pref_pos) {
        let opp = cfg.placement.opposite();
        let opp_pos = primary_coord(opp, anchor, size, cfg.offset);
        let pref_avail = available_primary(cfg.placement, anchor, viewport, cfg.offset, pad);
        let opp_avail = available_primary(opp, anchor, viewport, cfg.offset, pad);
        if fits_primary(opp_pos) || opp_avail > pref_avail {
            effective = opp;
        }
    }
    let mut primary = primary_coord(effective, anchor, size, cfg.offset);
    if cfg.shift {
        primary = clamp_safe(primary, pad, vp_primary - pad - item_primary);
    }
    let mut cross = cross_coord(effective, anchor, size, cfg.cross_offset);
    if cfg.shift {
        cross = clamp_safe(cross, pad, vp_cross - pad - item_cross);
    }
    let origin = if effective.is_vertical() {
        Point::new(cross, primary)
    } else {
        Point::new(primary, cross)
    };
    (origin, effective)
}

fn resolve_point(cfg: &PointPlacement, viewport: Size, size: Size) -> (Point, AnchorPlacement) {
    let pad = cfg.padding;
    let px = cfg.point.x() + cfg.offset.x();
    let py = cfg.point.y() + cfg.offset.y();
    let pt_rect = Rect::new(px, py, px, py);
    let (vp_primary, item_primary, vp_cross, item_cross) = if cfg.placement.is_vertical() {
        (
            viewport.height(),
            size.height(),
            viewport.width(),
            size.width(),
        )
    } else {
        (
            viewport.width(),
            size.width(),
            viewport.height(),
            size.height(),
        )
    };
    let fits_primary = |pos: f64| pos >= pad && pos + item_primary <= vp_primary - pad;
    let fits_cross = |pos: f64| pos >= pad && pos + item_cross <= vp_cross - pad;

    let mut effective = cfg.placement;
    if cfg.flip {
        let pref_p = primary_coord(effective, pt_rect, size, 0.0);
        if !fits_primary(pref_p) {
            let opp = effective.opposite();
            let opp_p = primary_coord(opp, pt_rect, size, 0.0);
            if fits_primary(opp_p) {
                effective = opp;
            }
        }
        let pref_c = cross_coord(effective, pt_rect, size, 0.0);
        if !fits_cross(pref_c) {
            let flipped_c = effective.flip_cross();
            if flipped_c != effective {
                let opp_c = cross_coord(flipped_c, pt_rect, size, 0.0);
                if fits_cross(opp_c) {
                    effective = flipped_c;
                }
            }
        }
    }
    let mut primary = primary_coord(effective, pt_rect, size, 0.0);
    let mut cross = cross_coord(effective, pt_rect, size, 0.0);
    if cfg.shift {
        primary = clamp_safe(primary, pad, vp_primary - pad - item_primary);
        cross = clamp_safe(cross, pad, vp_cross - pad - item_cross);
    }
    let origin = if effective.is_vertical() {
        Point::new(cross, primary)
    } else {
        Point::new(primary, cross)
    };
    (origin, effective)
}
