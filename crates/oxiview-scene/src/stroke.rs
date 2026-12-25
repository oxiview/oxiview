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

/// Alternating painted and skipped lengths in path-local logical points.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct StrokeDash {
    /// Inline interval storage, starting with a painted length.
    pub intervals: [f64; 4],
    /// Number of active intervals, either two or four.
    pub len: u8,
    /// Distance into the repeating pattern at each trimmed subpath's start, in logical points.
    pub offset: f64,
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
    /// Alternating painted and skipped lengths after trimming. `None` paints continuously.
    pub dash: Option<StrokeDash>,
    /// Start of the visible interval as a fraction of each subpath's arc length.
    pub trim_start: f64,
    /// End of the visible interval as a fraction of each subpath's arc length.
    pub trim_end: f64,
    /// Phase shift along each subpath's arc length before slicing the trimmed interval.
    /// Wraps modulo `1.0` so a partial stroke can animate seamlessly around a closed contour.
    pub trim_offset: f64,
}

impl StrokeDash {
    /// Creates a repeating painted length and gap in path-local logical points.
    pub const fn binary(on: f64, off: f64) -> Self {
        Self {
            intervals: [on, off, 0.0, 0.0],
            len: 2,
            offset: 0.0,
        }
    }

    /// Creates two alternating paint/gap pairs in path-local logical points.
    pub const fn quad(intervals: [f64; 4]) -> Self {
        Self {
            intervals,
            len: 4,
            offset: 0.0,
        }
    }

    /// Sets the signed distance into the repeating pattern, in path-local logical points.
    pub const fn with_offset(mut self, offset: f64) -> Self {
        self.offset = offset;
        self
    }

    /// Returns the active lengths in logical points, or an empty slice for an invalid count.
    pub fn intervals(&self) -> &[f64] {
        match self.len {
            2 => &self.intervals[..2],
            4 => &self.intervals,
            _ => &[],
        }
    }

    fn validate(&self) -> Result<(), Error> {
        let intervals = self.intervals();
        let period: f64 = intervals.iter().sum();
        if !self.offset.is_finite()
            || !period.is_finite()
            || period <= 0.0
            || intervals.iter().any(|&length| length < 0.0)
        {
            return Err(Error::InvalidDashPattern);
        }
        Ok(())
    }
}

impl StrokeStyle {
    /// Creates a stroke in logical points with flat caps, miter joins and a miter limit of four.
    pub const fn new(width: f64) -> Self {
        Self {
            width,
            cap: StrokeCap::Butt,
            join: StrokeJoin::Miter,
            miter_limit: 4.0,
            dash: None,
            trim_start: 0.0,
            trim_end: 1.0,
            trim_offset: 0.0,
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

    /// Repeats the dash pattern from the start of each trimmed subpath.
    pub const fn with_dash(mut self, dash: StrokeDash) -> Self {
        self.dash = Some(dash);
        self
    }

    /// Sets a repeating painted length and gap in path-local logical points.
    pub const fn dashed(self, on: f64, off: f64) -> Self {
        self.with_dash(StrokeDash::binary(on, off))
    }

    /// Keeps the arc between ordered fractions in `0.0..=1.0` on each subpath.
    /// Equal fractions paint nothing. A partial closed contour gains open caps.
    /// Scene edits reject reversed, nonfinite, or out-of-range fractions.
    pub const fn with_trim(mut self, start: f64, end: f64) -> Self {
        self.trim_start = start;
        self.trim_end = end;
        self
    }

    /// Shifts the trimmed interval along each subpath, wrapping modulo `1.0`.
    /// Scene edits reject nonfinite offsets.
    pub const fn with_trim_offset(mut self, offset: f64) -> Self {
        self.trim_offset = offset;
        self
    }

    pub(super) fn validate(self) -> Result<(), Error> {
        if !self.width.is_finite() || self.width < 0.0 {
            return Err(Error::InvalidStrokeWidth);
        }
        if !self.miter_limit.is_finite() || self.miter_limit < 1.0 {
            return Err(Error::InvalidMiterLimit);
        }
        self.validate_trim()?;
        if let Some(dash) = self.dash {
            dash.validate()?;
        }
        Ok(())
    }

    pub(super) fn validate_trim(&self) -> Result<(), Error> {
        if !(0.0..=1.0).contains(&self.trim_start)
            || !(self.trim_start..=1.0).contains(&self.trim_end)
            || !self.trim_offset.is_finite()
        {
            return Err(Error::InvalidStrokeTrim);
        }
        Ok(())
    }
}

impl Default for StrokeStyle {
    fn default() -> Self {
        Self::new(1.0)
    }
}
