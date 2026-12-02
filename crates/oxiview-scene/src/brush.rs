//! Defines primitive-local paints and validates gradient geometry and stops at scene ingress.

use crate::Error;
use oxiview_base::{Color, Point};

/// One gradient stop, validated when inserted into a scene.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorStop {
    /// Position in the inclusive unit interval.
    pub position: f64,
    /// Straight-alpha sRGB color.
    pub color: Color,
}

/// Paint in the local coordinate space of its primitive, measured in logical points.
/// Gradients require at least two stops in nondecreasing position order. Equal positions
/// form a hard transition. Colors extend past the first and last stops.
#[derive(Clone, Debug, PartialEq)]
pub enum Brush {
    /// Uniform color.
    Solid(Color),
    /// A gradient along the directed segment between two points.
    /// Coincident endpoints sample position zero, including its last equal stop.
    LinearGradient(Point, Point, Vec<ColorStop>),
    /// A two-circle radial gradient. A point at the common center of concentric circles
    /// with a zero starting radius samples the start of the gradient.
    /// Two identical circles sample position zero everywhere, including its last equal stop.
    RadialGradient {
        /// First circle's center in local logical points.
        start_center: Point,
        /// First circle's nonnegative radius in logical points.
        start_radius: f64,
        /// Last circle's center in local logical points.
        end_center: Point,
        /// Last circle's nonnegative radius in logical points.
        end_radius: f64,
        /// Ordered colors from the starting circle to the ending circle.
        stops: Vec<ColorStop>,
    },
    /// An angular gradient measured clockwise from the local positive x-axis
    /// in a y-down coordinate system.
    SweepGradient {
        /// Center of rotation in local logical points.
        center: Point,
        /// Starting angle in radians.
        start_angle: f64,
        /// Ending angle in radians, strictly greater than the starting angle.
        end_angle: f64,
        /// Ordered colors over the angular interval.
        stops: Vec<ColorStop>,
    },
}

impl Brush {
    pub(super) fn validate(&self) -> Result<(), Error> {
        let stops = match self {
            Self::Solid(_) => return Ok(()),
            Self::LinearGradient(_, _, stops) => stops,
            Self::RadialGradient {
                start_center,
                start_radius,
                end_center,
                end_radius,
                stops,
            } => {
                if !valid_circle(*start_center, *start_radius)
                    || !valid_circle(*end_center, *end_radius)
                {
                    return Err(Error::InvalidGradient);
                }
                stops
            }
            Self::SweepGradient {
                center,
                start_angle,
                end_angle,
                stops,
            } => {
                if !finite_point(*center)
                    || !start_angle.is_finite()
                    || !end_angle.is_finite()
                    || start_angle >= end_angle
                {
                    return Err(Error::InvalidGradient);
                }
                stops
            }
        };
        if stops.len() < 2
            || stops
                .iter()
                .any(|stop| !(0.0..=1.0).contains(&stop.position))
            || stops
                .windows(2)
                .any(|pair| pair[0].position > pair[1].position)
        {
            return Err(Error::InvalidGradient);
        }
        Ok(())
    }
}

fn finite_point(point: Point) -> bool {
    point.x().is_finite() && point.y().is_finite()
}

fn valid_circle(center: Point, radius: f64) -> bool {
    finite_point(center) && radius.is_finite() && radius >= 0.0
}
