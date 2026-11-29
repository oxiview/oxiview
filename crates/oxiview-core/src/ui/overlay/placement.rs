//! Overlay placement value types, geometry validation, and same-pass collision solver.

use crate::ui::{NodeId, UiError};
use oxiview_base::{Color, Point, Rect, Size};

/// Stacking and modality band for a window-level overlay surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverlayLayer {
    /// Transient floating surfaces (menus, popovers, select lists, tooltips).
    #[default]
    Overlay,
    /// Modal surfaces (dialogs, alert dialogs, command palettes, sheets) that
    /// make lower layers inert and trap Tab focus.
    Modal,
    /// Non-modal notifications rendered above both Overlay and Modal bands.
    Toast,
}

/// Twelve-way placement around an anchor rectangle or point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnchorPlacement {
    /// Above the anchor, aligned to its start (left) edge.
    TopStart,
    /// Above the anchor, centered horizontally.
    Top,
    /// Above the anchor, aligned to its end (right) edge.
    TopEnd,
    /// Below the anchor, aligned to its start (left) edge.
    #[default]
    BottomStart,
    /// Below the anchor, centered horizontally.
    Bottom,
    /// Below the anchor, aligned to its end (right) edge.
    BottomEnd,
    /// Left of the anchor, aligned to its top edge.
    LeftStart,
    /// Left of the anchor, centered vertically.
    Left,
    /// Left of the anchor, aligned to its bottom edge.
    LeftEnd,
    /// Right of the anchor, aligned to its top edge.
    RightStart,
    /// Right of the anchor, centered vertically.
    Right,
    /// Right of the anchor, aligned to its bottom edge.
    RightEnd,
}

impl AnchorPlacement {
    /// Flips the primary side while preserving cross-axis alignment.
    pub const fn opposite(self) -> Self {
        match self {
            Self::TopStart => Self::BottomStart,
            Self::Top => Self::Bottom,
            Self::TopEnd => Self::BottomEnd,
            Self::BottomStart => Self::TopStart,
            Self::Bottom => Self::Top,
            Self::BottomEnd => Self::TopEnd,
            Self::LeftStart => Self::RightStart,
            Self::Left => Self::Right,
            Self::LeftEnd => Self::RightEnd,
            Self::RightStart => Self::LeftStart,
            Self::Right => Self::Left,
            Self::RightEnd => Self::LeftEnd,
        }
    }

    /// Whether the primary placement axis is vertical (`Top*` or `Bottom*`).
    pub const fn is_vertical(self) -> bool {
        matches!(
            self,
            Self::TopStart
                | Self::Top
                | Self::TopEnd
                | Self::BottomStart
                | Self::Bottom
                | Self::BottomEnd
        )
    }

    const fn flip_cross(self) -> Self {
        match self {
            Self::TopStart => Self::TopEnd,
            Self::TopEnd => Self::TopStart,
            Self::BottomStart => Self::BottomEnd,
            Self::BottomEnd => Self::BottomStart,
            Self::LeftStart => Self::LeftEnd,
            Self::LeftEnd => Self::LeftStart,
            Self::RightStart => Self::RightEnd,
            Self::RightEnd => Self::RightStart,
            Self::Top | Self::Bottom | Self::Left | Self::Right => self,
        }
    }
}

/// Alignment along one viewport axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewportAlign {
    /// Align to the leading edge plus viewport padding.
    Start,
    /// Center along the viewport axis.
    #[default]
    Center,
    /// Align to the trailing edge minus viewport padding.
    End,
}

/// Placement relative to the window viewport.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportPlacement {
    /// Horizontal viewport alignment.
    pub horizontal: ViewportAlign,
    /// Vertical viewport alignment.
    pub vertical: ViewportAlign,
    /// Additional logical translation before viewport clamping.
    pub offset: Point,
    /// Minimum inset from each viewport edge.
    pub padding: f64,
}

impl Default for ViewportPlacement {
    fn default() -> Self {
        Self::center()
    }
}

impl ViewportPlacement {
    /// Centers the overlay within the viewport with `16.0` logical padding.
    pub const fn center() -> Self {
        Self::new(ViewportAlign::Center, ViewportAlign::Center)
    }

    /// Aligns the overlay along both viewport axes with `16.0` logical padding.
    pub const fn new(horizontal: ViewportAlign, vertical: ViewportAlign) -> Self {
        Self {
            horizontal,
            vertical,
            offset: Point::new(0.0, 0.0),
            padding: 16.0,
        }
    }

    /// Sets the logical offset applied before clamping.
    pub const fn offset(mut self, offset: Point) -> Self {
        self.offset = offset;
        self
    }

    /// Sets the minimum viewport inset padding.
    pub const fn padding(mut self, padding: f64) -> Self {
        self.padding = padding;
        self
    }
}

/// Placement anchored to a retained trigger node's committed border box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnchoredPlacement {
    /// Retained anchor node identity.
    pub anchor: NodeId,
    /// Preferred side and cross-axis alignment around the anchor.
    pub placement: AnchorPlacement,
    /// Gap along the primary axis away from the anchor edge.
    pub offset: f64,
    /// Additional translation along the cross axis.
    pub cross_offset: f64,
    /// Minimum inset from each viewport edge.
    pub padding: f64,
    /// Whether to flip to the opposite side when overflowing the viewport.
    pub flip: bool,
    /// Whether to clamp into the padded viewport along primary and cross axes.
    pub shift: bool,
    /// Whether an `Auto`-width overlay adopts the anchor's committed width.
    pub match_anchor_width: bool,
}

impl AnchoredPlacement {
    /// Anchors to `anchor` with `offset: 4.0`, `padding: 8.0`, `flip: true`, and `shift: true`.
    pub const fn new(anchor: NodeId, placement: AnchorPlacement) -> Self {
        Self {
            anchor,
            placement,
            offset: 4.0,
            cross_offset: 0.0,
            padding: 8.0,
            flip: true,
            shift: true,
            match_anchor_width: false,
        }
    }

    /// Sets the primary-axis gap from the anchor edge.
    pub const fn offset(mut self, offset: f64) -> Self {
        self.offset = offset;
        self
    }

    /// Sets the cross-axis offset.
    pub const fn cross_offset(mut self, cross_offset: f64) -> Self {
        self.cross_offset = cross_offset;
        self
    }

    /// Sets the minimum viewport inset padding.
    pub const fn padding(mut self, padding: f64) -> Self {
        self.padding = padding;
        self
    }

    /// Enables or disables primary-axis collision flipping.
    pub const fn flip(mut self, flip: bool) -> Self {
        self.flip = flip;
        self
    }

    /// Enables or disables viewport clamping.
    pub const fn shift(mut self, shift: bool) -> Self {
        self.shift = shift;
        self
    }

    /// Enables or disables matching an `Auto` width to the anchor's border-box width.
    pub const fn match_anchor_width(mut self, match_anchor_width: bool) -> Self {
        self.match_anchor_width = match_anchor_width;
        self
    }
}

/// Placement anchored to an explicit window-space point (such as a context menu).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointPlacement {
    /// Target point in logical window coordinates.
    pub point: Point,
    /// Preferred direction relative to the point.
    pub placement: AnchorPlacement,
    /// Additional logical offset added to `point`.
    pub offset: Point,
    /// Minimum inset from each viewport edge.
    pub padding: f64,
    /// Whether to flip across the point when overflowing a viewport edge.
    pub flip: bool,
    /// Whether to clamp into the padded viewport.
    pub shift: bool,
}

impl PointPlacement {
    /// Places at `point` using `BottomStart`, `padding: 8.0`, `flip: true`, and `shift: true`.
    pub const fn new(point: Point) -> Self {
        Self {
            point,
            placement: AnchorPlacement::BottomStart,
            offset: Point::new(0.0, 0.0),
            padding: 8.0,
            flip: true,
            shift: true,
        }
    }

    /// Sets the preferred placement around `point`.
    pub const fn placement(mut self, placement: AnchorPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// Sets the logical offset added to `point`.
    pub const fn offset(mut self, offset: Point) -> Self {
        self.offset = offset;
        self
    }

    /// Sets the minimum viewport inset padding.
    pub const fn padding(mut self, padding: f64) -> Self {
        self.padding = padding;
        self
    }

    /// Enables or disables collision flipping around `point`.
    pub const fn flip(mut self, flip: bool) -> Self {
        self.flip = flip;
        self
    }

    /// Enables or disables viewport clamping.
    pub const fn shift(mut self, shift: bool) -> Self {
        self.shift = shift;
        self
    }
}

/// Window-space placement strategy for an overlay surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OverlayPlacement {
    /// Aligned within the window viewport.
    Viewport(ViewportPlacement),
    /// Positioned relative to a retained anchor node.
    Anchored(AnchoredPlacement),
    /// Positioned relative to a window-space point.
    AtPoint(PointPlacement),
}

impl Default for OverlayPlacement {
    fn default() -> Self {
        Self::center()
    }
}

impl OverlayPlacement {
    /// Centers the overlay in the window viewport.
    pub const fn center() -> Self {
        Self::Viewport(ViewportPlacement::center())
    }

    /// Aligns the overlay along both viewport axes.
    pub const fn viewport(horizontal: ViewportAlign, vertical: ViewportAlign) -> Self {
        Self::Viewport(ViewportPlacement::new(horizontal, vertical))
    }

    /// Anchors the overlay to `anchor` with default collision handling.
    pub const fn anchored(anchor: NodeId, placement: AnchorPlacement) -> Self {
        Self::Anchored(AnchoredPlacement::new(anchor, placement))
    }

    /// Places the overlay at a window-space `point`.
    pub const fn at_point(point: Point) -> Self {
        Self::AtPoint(PointPlacement::new(point))
    }

    pub(in crate::ui) const fn padding(self) -> f64 {
        match self {
            Self::Viewport(cfg) => cfg.padding,
            Self::Anchored(cfg) => cfg.padding,
            Self::AtPoint(cfg) => cfg.padding,
        }
    }
}

/// User interaction that requested dismissing an active overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DismissReason {
    /// Unmodified `Escape` key press.
    Escape,
    /// Pointer button press outside the overlay and its anchor.
    OutsidePress,
}

/// Retained configuration for a window-level overlay surface.
#[derive(Clone, Debug, PartialEq)]
pub struct OverlayConfig {
    /// Stacking and modality band.
    pub layer: OverlayLayer,
    /// Window-space placement rule.
    pub placement: OverlayPlacement,
    /// Optional window-filling backdrop drawn immediately beneath this overlay.
    pub scrim: Option<Color>,
    /// Whether activating the overlay focuses its first eligible descendant.
    pub auto_focus: bool,
    /// Whether closing the overlay restores focus to the prior invoker when eligible.
    pub restore_focus: bool,
    /// Whether an unmodified `Escape` press dismisses this overlay.
    pub dismiss_on_escape: bool,
    /// Whether pressing outside the overlay (and its anchor) dismisses this overlay.
    pub dismiss_on_outside_press: bool,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self::new(OverlayLayer::Overlay, OverlayPlacement::default())
    }
}

impl OverlayConfig {
    /// Creates an overlay configuration with standard defaults for `layer`.
    pub fn new(layer: OverlayLayer, placement: OverlayPlacement) -> Self {
        match layer {
            OverlayLayer::Overlay => Self {
                layer,
                placement,
                scrim: None,
                auto_focus: false,
                restore_focus: true,
                dismiss_on_escape: true,
                dismiss_on_outside_press: true,
            },
            OverlayLayer::Modal => Self {
                layer,
                placement,
                scrim: Some(Color::from_rgba8(0, 0, 0, 56)),
                auto_focus: true,
                restore_focus: true,
                dismiss_on_escape: true,
                dismiss_on_outside_press: false,
            },
            OverlayLayer::Toast => Self {
                layer,
                placement,
                scrim: None,
                auto_focus: false,
                restore_focus: false,
                dismiss_on_escape: false,
                dismiss_on_outside_press: false,
            },
        }
    }

    /// Preset for a transient anchored popover or select dropdown.
    pub fn popover(anchor: NodeId, placement: AnchorPlacement) -> Self {
        Self {
            layer: OverlayLayer::Overlay,
            placement: OverlayPlacement::anchored(anchor, placement),
            scrim: None,
            auto_focus: false,
            restore_focus: true,
            dismiss_on_escape: true,
            dismiss_on_outside_press: true,
        }
    }

    /// Preset for a centered modal dialog with backdrop scrim and focus trap.
    pub fn modal() -> Self {
        Self {
            layer: OverlayLayer::Modal,
            placement: OverlayPlacement::center(),
            scrim: Some(Color::from_rgba8(0, 0, 0, 56)),
            auto_focus: true,
            restore_focus: true,
            dismiss_on_escape: true,
            dismiss_on_outside_press: false,
        }
    }

    /// Preset for a pointer-positioned context menu.
    pub fn context_menu(point: Point) -> Self {
        Self {
            layer: OverlayLayer::Overlay,
            placement: OverlayPlacement::at_point(point),
            scrim: None,
            auto_focus: true,
            restore_focus: true,
            dismiss_on_escape: true,
            dismiss_on_outside_press: true,
        }
    }

    /// Preset for a non-interactive anchored tooltip.
    pub fn tooltip(anchor: NodeId, placement: AnchorPlacement) -> Self {
        Self {
            layer: OverlayLayer::Overlay,
            placement: OverlayPlacement::anchored(anchor, placement),
            scrim: None,
            auto_focus: false,
            restore_focus: false,
            dismiss_on_escape: false,
            dismiss_on_outside_press: false,
        }
    }

    /// Preset for a non-modal toast notification rendered above modals.
    pub fn toast(horizontal: ViewportAlign, vertical: ViewportAlign) -> Self {
        Self {
            layer: OverlayLayer::Toast,
            placement: OverlayPlacement::viewport(horizontal, vertical),
            scrim: None,
            auto_focus: false,
            restore_focus: false,
            dismiss_on_escape: false,
            dismiss_on_outside_press: false,
        }
    }

    /// Sets the overlay stacking band.
    pub fn layer(mut self, layer: OverlayLayer) -> Self {
        self.layer = layer;
        self
    }

    /// Sets the placement rule.
    pub fn placement(mut self, placement: OverlayPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// Sets or clears the backdrop scrim color.
    pub fn scrim(mut self, scrim: Option<Color>) -> Self {
        self.scrim = scrim;
        self
    }

    /// Enables or disables automatic focus entry on activation.
    pub fn auto_focus(mut self, auto_focus: bool) -> Self {
        self.auto_focus = auto_focus;
        self
    }

    /// Enables or disables focus restoration on close.
    pub fn restore_focus(mut self, restore_focus: bool) -> Self {
        self.restore_focus = restore_focus;
        self
    }

    /// Enables or disables `Escape` dismissal.
    pub fn dismiss_on_escape(mut self, dismiss_on_escape: bool) -> Self {
        self.dismiss_on_escape = dismiss_on_escape;
        self
    }

    /// Enables or disables outside-press dismissal.
    pub fn dismiss_on_outside_press(mut self, dismiss_on_outside_press: bool) -> Self {
        self.dismiss_on_outside_press = dismiss_on_outside_press;
        self
    }
}

fn valid_coord(value: f64) -> bool {
    value.is_finite() && value.abs() <= f64::from(f32::MAX)
}

fn valid_padding(padding: f64) -> bool {
    padding.is_finite() && padding >= 0.0 && padding <= f64::from(f32::MAX)
}

pub(in crate::ui) fn validate_config_geometry(config: &OverlayConfig) -> Result<(), UiError> {
    if let Some(color) = config.scrim {
        let [r, g, b, a] = color.to_srgb();
        if ![r, g, b, a].into_iter().all(f32::is_finite) || !(0.0..=1.0).contains(&a) {
            return Err(UiError::Style("invalid overlay placement geometry".into()));
        }
    }
    let valid = match config.placement {
        OverlayPlacement::Viewport(vp) => {
            valid_coord(vp.offset.x()) && valid_coord(vp.offset.y()) && valid_padding(vp.padding)
        }
        OverlayPlacement::Anchored(anc) => {
            valid_coord(anc.offset) && valid_coord(anc.cross_offset) && valid_padding(anc.padding)
        }
        OverlayPlacement::AtPoint(pt) => {
            valid_coord(pt.point.x())
                && valid_coord(pt.point.y())
                && valid_coord(pt.offset.x())
                && valid_coord(pt.offset.y())
                && valid_padding(pt.padding)
        }
    };
    if !valid {
        return Err(UiError::Style("invalid overlay placement geometry".into()));
    }
    Ok(())
}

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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::ui::UiTree;

    fn dummy_node() -> NodeId {
        let tree = UiTree::new().unwrap();
        tree.root()
    }

    #[test]
    fn twelve_way_anchor_opposites_and_axes() {
        let vertical = [
            (AnchorPlacement::TopStart, AnchorPlacement::BottomStart),
            (AnchorPlacement::Top, AnchorPlacement::Bottom),
            (AnchorPlacement::TopEnd, AnchorPlacement::BottomEnd),
        ];
        for (a, b) in vertical {
            assert!(a.is_vertical());
            assert!(b.is_vertical());
            assert_eq!(a.opposite(), b);
            assert_eq!(b.opposite(), a);
        }
        let horizontal = [
            (AnchorPlacement::LeftStart, AnchorPlacement::RightStart),
            (AnchorPlacement::Left, AnchorPlacement::Right),
            (AnchorPlacement::LeftEnd, AnchorPlacement::RightEnd),
        ];
        for (a, b) in horizontal {
            assert!(!a.is_vertical());
            assert!(!b.is_vertical());
            assert_eq!(a.opposite(), b);
            assert_eq!(b.opposite(), a);
        }
    }

    #[test]
    fn solver_flips_and_shifts_anchored_and_handles_zero_viewport() {
        let id = dummy_node();
        let vp = Size::new(800.0, 600.0);
        let size = Size::new(160.0, 140.0);
        let corner_btn = Rect::new(700.0, 500.0, 780.0, 540.0);
        let cfg = AnchoredPlacement::new(id, AnchorPlacement::BottomStart);
        let (origin, resolved) =
            resolve_placement(OverlayPlacement::Anchored(cfg), vp, size, corner_btn);
        assert_eq!(resolved, Some(AnchorPlacement::TopStart));
        assert_eq!(origin, Point::new(800.0 - 8.0 - 160.0, 500.0 - 4.0 - 140.0));

        // Tiny 0x0 viewport must never panic even when padding + size > viewport.
        let (tiny_origin, _) = resolve_placement(
            OverlayPlacement::Anchored(cfg),
            Size::new(0.0, 0.0),
            size,
            corner_btn,
        );
        assert_eq!(tiny_origin, Point::new(8.0, 8.0));
    }

    #[test]
    fn solver_flips_context_menu_at_point_on_both_axes() {
        let vp = Size::new(400.0, 300.0);
        let size = Size::new(120.0, 100.0);
        let cfg = PointPlacement::new(Point::new(350.0, 260.0));
        let (origin, resolved) =
            resolve_placement(OverlayPlacement::AtPoint(cfg), vp, size, Rect::default());
        assert_eq!(resolved, Some(AnchorPlacement::TopEnd));
        assert_eq!(origin, Point::new(230.0, 160.0));
    }
}
