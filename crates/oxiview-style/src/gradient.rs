//! Node-local background gradient declarations, independent of Scene geometry.

use oxiview_base::Color;

/// A straight-sRGB color at a fractional position along a gradient line.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct GradientStop {
    /// Position on the gradient line in the inclusive unit interval.
    pub position: f64,
    /// Straight-sRGB color, including alpha.
    pub color: Color,
}

/// A linear gradient spanning a node's logical border box.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct LinearGradient {
    /// Clockwise CSS angle in degrees. Zero points up, 90 right and 180 down.
    pub angle_deg: f64,
    /// At least two stops in nondecreasing order. Equal positions give a hard edge.
    pub stops: Vec<GradientStop>,
}
