//! Defines the local geometry of a centered Bézier path stroke.

use crate::Error;

/// Shape of both endpoints of an open subpath.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrokeCap {
    /// End flush with the endpoint, perpendicular to the path.
    #[default]
    Butt,
    /// Extend by a semicircle with radius equal to half the stroke width.
    Round,
    /// Extend the flat cap by half the stroke width.
    Square,
}

/// Shape joining two consecutive segments of a stroked subpath.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrokeJoin {
    /// Extend the outside edges to their intersection, subject to the miter limit.
    #[default]
    Miter,
    /// Connect the outside edges with a circular arc.
    Round,
    /// Connect the outside edges with a straight segment.
    Bevel,
}

/// Geometry of a centered stroke in the path's local coordinate space.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct StrokeStyle {
    /// Full width in local logical points. Zero paints nothing.
    pub width: f64,
    /// Cap at each endpoint of an open subpath.
    pub cap: StrokeCap,
    /// Join at each shared vertex, including the seam on a closed subpath.
    pub join: StrokeJoin,
    /// Maximum ratio of miter length to stroke width before beveling, at least one.
    pub miter_limit: f64,
}

impl StrokeStyle {
    /// Creates a stroke in logical points with flat caps, miter joins and a miter limit of four.
    pub const fn new(width: f64) -> Self {
        Self {
            width,
            cap: StrokeCap::Butt,
            join: StrokeJoin::Miter,
            miter_limit: 4.0,
        }
    }

    /// Creates a stroke in logical points with round caps and round joins.
    pub const fn round(width: f64) -> Self {
        Self::new(width)
            .with_cap(StrokeCap::Round)
            .with_join(StrokeJoin::Round)
    }

    /// Sets the cap for both open endpoints.
    pub const fn with_cap(mut self, cap: StrokeCap) -> Self {
        self.cap = cap;
        self
    }

    /// Sets the join at each shared vertex.
    pub const fn with_join(mut self, join: StrokeJoin) -> Self {
        self.join = join;
        self
    }

    /// Sets the dimensionless miter limit.
    pub const fn with_miter_limit(mut self, miter_limit: f64) -> Self {
        self.miter_limit = miter_limit;
        self
    }

    pub(super) fn validate(self) -> Result<(), Error> {
        if !self.width.is_finite() || self.width < 0.0 {
            return Err(Error::InvalidStrokeWidth);
        }
        if !self.miter_limit.is_finite() || self.miter_limit < 1.0 {
            return Err(Error::InvalidMiterLimit);
        }
        Ok(())
    }
}

impl Default for StrokeStyle {
    fn default() -> Self {
        Self::new(1.0)
    }
}
