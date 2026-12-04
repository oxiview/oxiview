//! Finite uniform world-to-viewport camera in logical points.

use oxiview_base::{Affine, Point, Rect, Size};
use std::ops::RangeInclusive;

/// Uniform scale followed by a translation in local viewport points.
#[derive(Debug, Clone, Copy, PartialEq)]
#[must_use]
pub struct Viewport2D {
    pan: Point,
    zoom: f64,
}
impl Default for Viewport2D {
    fn default() -> Self {
        Self::new(Point::default(), 1.)
    }
}
impl Viewport2D {
    /// Smallest supported finite zoom factor (`0.01%`, viewport points per world point).
    pub const MIN_ZOOM: f64 = 1e-4;
    /// Largest supported finite zoom factor (`1,000,000%`, viewport points per world point).
    pub const MAX_ZOOM: f64 = 1e4;
    /// Default unrestricted interactive zoom range (`MIN_ZOOM..=MAX_ZOOM`).
    pub const UNBOUNDED_LIMITS: RangeInclusive<f64> = Self::MIN_ZOOM..=Self::MAX_ZOOM;

    /// Creates a camera with finite pan and scale in [`Self::MIN_ZOOM`] through [`Self::MAX_ZOOM`].
    pub fn new(pan: Point, zoom: f64) -> Self {
        Self {
            pan: if pan.x().is_finite() && pan.y().is_finite() {
                pan
            } else {
                Point::default()
            },
            zoom: if zoom.is_finite() {
                zoom.clamp(Self::MIN_ZOOM, Self::MAX_ZOOM)
            } else {
                1.
            },
        }
    }
    /// Translation in viewport points.
    pub fn pan(&self) -> Point {
        self.pan
    }
    /// Viewport points per world point.
    pub fn zoom(&self) -> f64 {
        self.zoom
    }
    /// Formats the zoom factor as a human-readable percentage across all octaves.
    pub fn format_percent(self) -> String {
        let pct = self.zoom * 100.;
        if pct >= 10. {
            format!("{pct:.0}%")
        } else if pct >= 1. {
            format!("{pct:.1}%")
        } else {
            format!("{pct:.2}%")
        }
    }
    /// World-to-viewport affine.
    pub fn to_affine(self) -> Affine {
        Affine::new([self.zoom, 0., 0., self.zoom, self.pan.x(), self.pan.y()])
    }
    /// Maps a world point into local viewport points.
    pub fn world_to_view(self, world: Point) -> Point {
        self.to_affine().transform_point(world)
    }
    /// Maps local viewport points back to world space.
    pub fn view_to_world(self, view: Point) -> Point {
        Point::new(
            (view.x() - self.pan.x()) / self.zoom,
            (view.y() - self.pan.y()) / self.zoom,
        )
    }
    /// Maps world rectangle edges into local viewport points.
    pub fn world_rect_to_view(self, rect: Rect) -> Rect {
        map_rect(rect, |p| self.world_to_view(p))
    }
    /// Maps local viewport edges into world coordinates.
    pub fn view_rect_to_world(self, rect: Rect) -> Rect {
        map_rect(rect, |p| self.view_to_world(p))
    }
    /// Translates by a delta in viewport points.
    pub fn pan_by(self, delta_view: Point) -> Self {
        Self::new(
            Point::new(self.pan.x() + delta_view.x(), self.pan.y() + delta_view.y()),
            self.zoom,
        )
    }
    /// Scales around a stationary local point within the requested zoom range.
    pub fn zoom_around(self, anchor_view: Point, factor: f64, limits: RangeInclusive<f64>) -> Self {
        if !factor.is_finite()
            || factor <= 0.
            || !anchor_view.x().is_finite()
            || !anchor_view.y().is_finite()
        {
            return self;
        }
        let zoom = limited((self.zoom * factor).min(Self::MAX_ZOOM), limits);
        let p = self.view_to_world(anchor_view);
        Self::new(
            Point::new(
                anchor_view.x() - p.x() * zoom,
                anchor_view.y() - p.y() * zoom,
            ),
            zoom,
        )
    }
    /// Fits world bounds inside a local viewport with symmetric logical-point padding.
    pub fn fit_bounds(bounds: Rect, size: Size, padding: f64, limits: RangeInclusive<f64>) -> Self {
        let [l, t, r, b] = bounds.edges();
        if ![l, t, r, b, size.width(), size.height(), padding]
            .into_iter()
            .all(f64::is_finite)
            || size.width() <= 0.
            || size.height() <= 0.
        {
            return Self::default();
        }
        let w = (r - l).abs();
        let h = (b - t).abs();
        let inset = 2. * padding.max(0.);
        let scale = match (w > 0., h > 0.) {
            (true, true) => ((size.width() - inset) / w).min((size.height() - inset) / h),
            (true, false) => (size.width() - inset) / w,
            (false, true) => (size.height() - inset) / h,
            _ => 1.,
        };
        let zoom = limited(scale, limits);
        Self::new(
            Point::new(
                size.width() * 0.5 - (l * 0.5 + r * 0.5) * zoom,
                size.height() * 0.5 - (t * 0.5 + b * 0.5) * zoom,
            ),
            zoom,
        )
    }
}
fn limited(value: f64, limits: RangeInclusive<f64>) -> f64 {
    let (lo, hi) = limits.into_inner();
    let (lo, hi) = if lo.is_finite() && hi.is_finite() && lo <= hi {
        (
            lo.clamp(Viewport2D::MIN_ZOOM, Viewport2D::MAX_ZOOM),
            hi.clamp(Viewport2D::MIN_ZOOM, Viewport2D::MAX_ZOOM),
        )
    } else {
        (Viewport2D::MIN_ZOOM, Viewport2D::MAX_ZOOM)
    };
    if value.is_finite() {
        value.clamp(lo, hi)
    } else {
        hi
    }
}
fn map_rect(rect: Rect, map: impl Fn(Point) -> Point) -> Rect {
    let [l, t, r, b] = rect.edges();
    let a = map(Point::new(l, t));
    let z = map(Point::new(r, b));
    Rect::new(a.x(), a.y(), z.x(), z.y())
}
