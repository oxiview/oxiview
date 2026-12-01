//! Window-space overlay placement tests.

use super::*;
use crate::ui::UiTree;
use oxiview_base::{Rect, Size};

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
