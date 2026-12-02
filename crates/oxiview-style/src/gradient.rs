//! Node-local background gradient declarations, independent of Scene geometry.

use oxiview_base::{Color, Point};

/// A straight-sRGB color at a fractional position along a gradient.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct GradientStop {
    /// Position in the inclusive unit interval.
    pub position: f64,
    /// Straight-sRGB color, including alpha.
    pub color: Color,
}

/// A gradient covering a node's logical border box. Stops must number at least two
/// and be in nondecreasing order. Equal positions give a hard edge.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub enum BackgroundGradient {
    /// A linear gradient spanning the border box.
    Linear {
        /// Clockwise CSS angle in degrees. Zero points up, 90 right and 180 down.
        angle_deg: f64,
        /// Colors along the gradient line.
        stops: Vec<GradientStop>,
    },
    /// A two-circle gradient, including concentric and focal gradients.
    Radial {
        /// First circle center, in logical points from the border-box top left.
        start_center: Point,
        /// First circle radius in nonnegative logical points.
        start_radius: f64,
        /// Last circle center, in logical points from the border-box top left.
        end_center: Point,
        /// Last circle radius in nonnegative logical points.
        end_radius: f64,
        /// Colors from the first circle to the last.
        stops: Vec<GradientStop>,
    },
    /// A clockwise angular gradient in the node's y-down coordinate system.
    Sweep {
        /// Center in logical points from the border-box top left.
        center: Point,
        /// Initial angle in radians clockwise from the positive x axis.
        start_angle: f64,
        /// Final angle in radians, greater than the initial angle.
        end_angle: f64,
        /// Colors from the initial angle to the final angle.
        stops: Vec<GradientStop>,
    },
}

impl BackgroundGradient {
    /// The straight-sRGB color stops in declaration order.
    pub fn stops(&self) -> &[GradientStop] {
        match self {
            Self::Linear { stops, .. } | Self::Radial { stops, .. } | Self::Sweep { stops, .. } => {
                stops
            }
        }
    }
}
