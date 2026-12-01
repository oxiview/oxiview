//! Places ordinary sibling windows on the main thread inside a screen's work area.
//! The cascade preserves the requested size and keeps the top-left corner accessible.

use objc2_foundation::{NSPoint, NSRect, NSSize};

const CASCADE_STEP: f64 = 80.0;

/// Places a new frame down and right from the last sibling, opening another
/// position when the cascade reaches the screen edge. Keep the requested size
/// and the top-left corner accessible even when the frame exceeds the screen.
pub(super) fn cascaded_origin(
    visible: NSRect,
    size: NSSize,
    siblings: &[NSRect],
) -> Option<NSPoint> {
    let left = visible.origin.x;
    let top = visible.origin.y + visible.size.height;
    let width = visible.size.width - size.width;
    let height = visible.size.height - size.height;
    if ![left, top, width, height, size.height]
        .into_iter()
        .all(f64::is_finite)
    {
        return None;
    }
    let horizontal = width.max(0.0);
    let vertical = height.max(0.0);
    let right = left + horizontal;
    let bottom = top - vertical;
    // Nonnegative extents order the clamp bounds. Reject overflowed screen edges.
    if !right.is_finite() || !bottom.is_finite() {
        return None;
    }
    let origin = |point: NSPoint| NSPoint::new(point.x, point.y - size.height);
    let Some(last) = siblings.last() else {
        return Some(origin(NSPoint::new(
            left + horizontal / 2.0,
            top - vertical / 2.0,
        )));
    };
    let preferred = NSPoint::new(
        (last.origin.x + CASCADE_STEP).clamp(left, right),
        (last.origin.y + last.size.height - CASCADE_STEP).clamp(bottom, top),
    );
    let separation = |point: NSPoint| {
        siblings.iter().fold(f64::INFINITY, |closest, sibling| {
            let dx = (point.x - sibling.origin.x).abs();
            let dy = (point.y - (sibling.origin.y + sibling.size.height)).abs();
            closest.min(dx.max(dy))
        })
    };
    let mut best = (preferred, separation(preferred));
    if best.1 >= CASCADE_STEP / 2.0 {
        return Some(origin(preferred));
    }

    let columns = (horizontal / CASCADE_STEP).ceil().max(1.0) as usize;
    let rows = (vertical / CASCADE_STEP).ceil().max(1.0) as usize;
    for row in 0..=rows {
        for column in 0..=columns {
            let candidate = NSPoint::new(
                left + horizontal * (column as f64 / columns as f64),
                top - vertical * (row as f64 / rows as f64),
            );
            let distance = separation(candidate);
            if distance >= CASCADE_STEP / 2.0 {
                return Some(origin(candidate));
            }
            if distance > best.1 {
                best = (candidate, distance);
            }
        }
    }
    Some(origin(best.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cascades_different_sizes_on_a_screen_with_negative_origins() {
        let visible = NSRect::new(NSPoint::new(-1920.0, -200.0), NSSize::new(1280.0, 900.0));
        let cedar_size = NSSize::new(900.0, 682.0);
        let harbor_size = NSSize::new(846.0, 632.0);
        let cedar = cascaded_origin(visible, cedar_size, &[]).unwrap();
        assert_eq!(cedar, NSPoint::new(-1730.0, -91.0));
        let harbor =
            cascaded_origin(visible, harbor_size, &[NSRect::new(cedar, cedar_size)]).unwrap();
        assert_eq!(harbor, NSPoint::new(-1650.0, -121.0));
        assert_eq!(
            harbor.y + harbor_size.height,
            cedar.y + cedar_size.height - CASCADE_STEP
        );
    }

    #[test]
    fn wraps_at_the_bottom_right_without_reusing_occupied_positions() {
        let visible = NSRect::new(NSPoint::new(-100.0, -300.0), NSSize::new(500.0, 460.0));
        let size = NSSize::new(260.0, 220.0);
        let bottom_right = NSPoint::new(140.0, -300.0);
        let mut siblings = vec![NSRect::new(bottom_right, size)];
        for _ in 0..10 {
            let next = cascaded_origin(visible, size, &siblings).unwrap();
            assert!(next.x >= -100.0 && next.x <= 140.0);
            assert!(next.y >= -300.0 && next.y <= -60.0);
            assert!(siblings.iter().all(|sibling| sibling.origin != next));
            siblings.push(NSRect::new(next, size));
        }
    }

    #[test]
    fn keeps_oversized_frames_accessible_and_uses_small_remaining_space() {
        let visible = NSRect::new(NSPoint::new(-500.0, 100.0), NSSize::new(500.0, 400.0));
        let size = NSSize::new(600.0, 390.0);
        let first = cascaded_origin(visible, size, &[]).unwrap();
        assert_eq!(first, NSPoint::new(-500.0, 105.0));
        let next = cascaded_origin(visible, size, &[NSRect::new(first, size)]).unwrap();
        assert_eq!(next, NSPoint::new(-500.0, 100.0));
        let oversized = NSSize::new(600.0, 450.0);
        assert_eq!(
            cascaded_origin(visible, oversized, &[NSRect::new(first, size)]).unwrap(),
            NSPoint::new(-500.0, 50.0),
        );
    }

    #[test]
    fn cascade_rejects_nonfinite_screen_edges() {
        let visible = NSRect::new(NSPoint::new(f64::NAN, 0.0), NSSize::new(500.0, 460.0));
        assert!(cascaded_origin(visible, NSSize::new(260.0, 220.0), &[]).is_none());
    }
}
