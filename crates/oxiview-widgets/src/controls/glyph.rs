//! Local vector outlines for control indicators and shortcut symbols.

#[cfg(not(feature = "button"))]
#[path = "glyph/ink.rs"]
mod ink;
#[cfg(feature = "button")]
#[path = "glyph/keycap.rs"]
pub(super) mod keycap;

#[cfg(not(feature = "button"))]
pub(super) use ink::adaptive_ink;
#[cfg(feature = "button")]
pub(super) use keycap::ink::adaptive_ink;

#[cfg(any(feature = "button", feature = "text-field"))]
use oxiview_base::{BezierPath, PathCommand, Point};
#[cfg(any(feature = "button", feature = "text-field"))]
use oxiview_core::UiError;

#[cfg(any(feature = "button", feature = "text-field"))]
pub(super) fn circle(center: Point, radius: f64) -> Result<BezierPath, UiError> {
    circular_path(center, radius, true)
}

#[cfg(feature = "button")]
pub(super) fn upper_right_arc(center: Point, radius: f64) -> Result<BezierPath, UiError> {
    circular_path(center, radius, false)
}

#[cfg(any(feature = "button", feature = "text-field"))]
fn circular_path(center: Point, radius: f64, closed: bool) -> Result<BezierPath, UiError> {
    use PathCommand::{Close, CubicTo, MoveTo};
    // The tangent distance for a cubic quarter-circle of unit radius.
    const K: f64 = 4. / 3. * (std::f64::consts::SQRT_2 - 1.);
    let p = |x, y| Point::new(center.x() + x * radius, center.y() + y * radius);
    let mut commands = vec![MoveTo(p(1., 0.)), CubicTo(p(1., -K), p(K, -1.), p(0., -1.))];
    if closed {
        commands.extend([
            CubicTo(p(-K, -1.), p(-1., -K), p(-1., 0.)),
            CubicTo(p(-1., K), p(-K, 1.), p(0., 1.)),
            CubicTo(p(K, 1.), p(1., K), p(1., 0.)),
            Close,
        ]);
    }
    BezierPath::new(commands).map_err(|error| UiError::View(error.to_string()))
}
