//! Defines the device-space Gaussian kernel shared by raster adapters.

use crate::Error;
use oxiview_base::{Affine, BlurQuality, CornerRadii, Rect};
use std::sync::Arc;

/// One backdrop sample through a union of local rounded rectangles.
/// Overlapping pixels are filtered once. Use separate draws to cascade filters.
#[derive(Clone, Debug, PartialEq)]
pub struct BackdropGroup {
    /// Local border boxes and radii in logical points. An empty list draws nothing.
    pub panes: Arc<[(Rect, CornerRadii)]>,
    /// Requested standard deviation in logical points.
    pub sigma: f64,
    /// Broad accelerated filters allow a wider footprint and approximate sampling.
    pub quality: BlurQuality,
}

impl BackdropGroup {
    /// Yields nonempty, distinct contours in local points for a nonzero fill.
    /// Repeating a contour would otherwise double its antialiased edge coverage.
    pub fn contours(&self) -> impl Iterator<Item = (Rect, CornerRadii)> + '_ {
        let mut seen = std::collections::BTreeSet::new();
        self.panes.iter().copied().filter(move |(rect, radii)| {
            let [x, y, u, v] = rect.edges();
            let bits = |n: f64| if n == 0. { 0 } else { n.to_bits() };
            let bounds = [x.min(u), y.min(v), x.max(u), y.max(v)];
            x != u
                && y != v
                && (self.panes.len() == 1
                    || seen.insert((bounds.map(bits), radii.values().map(bits))))
        })
    }

    /// Returns the union bounds in local points, or the empty origin rectangle.
    pub fn bounds(&self) -> Rect {
        let mut bounds = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for (r, _) in self.panes.iter() {
            let [x, y, u, v] = r.edges();
            if x == u || y == v {
                continue;
            }
            bounds[0] = bounds[0].min(x.min(u));
            bounds[1] = bounds[1].min(y.min(v));
            bounds[2] = bounds[2].max(x.max(u));
            bounds[3] = bounds[3].max(y.max(v));
        }
        if !bounds[0].is_finite() {
            return Rect::default();
        }
        Rect::new(bounds[0], bounds[1], bounds[2], bounds[3])
    }

    /// Device-axis standard deviations in pixels. Wide filters support up to 256 px.
    pub fn sigmas(&self, transform: Affine) -> [f64; 2] {
        let [a, b, c, d, _, _] = transform.coefficients();
        [a.hypot(c), b.hypot(d)].map(|s| (self.sigma * s).min(256.))
    }

    /// Resolves the normalized CPU reference or the exact fallback kernels.
    pub fn kernels(&self, transform: Affine) -> [GaussianKernel; 2] {
        if self.quality == BlurQuality::Exact {
            GaussianKernel::for_transform(self.sigma, transform)
        } else {
            self.sigmas(transform)
                .map(|sigma| GaussianKernel::with_limit(sigma, 768))
        }
    }
}

/// One symmetric, normalized convolution kernel in physical pixels.
#[derive(Clone, Debug)]
pub struct GaussianKernel {
    weights: [f32; Self::MAX_RADIUS + 1],
    wide: Option<Box<[f32]>>,
    radius: usize,
}

impl GaussianKernel {
    /// Maximum radius of the original bounded Gaussian in physical pixels.
    pub const MAX_RADIUS: usize = 64;

    /// Resolves a local standard deviation in logical points to horizontal and vertical
    /// device-pixel kernels. Each device axis uses the length of its affine row, so a
    /// rotation preserves a circular blur and an axis-aligned stretch scales each axis.
    pub fn for_transform(sigma: f64, local_to_pixels: Affine) -> [Self; 2] {
        let [a, b, c, d, _, _] = local_to_pixels.coefficients();
        [a.hypot(c), b.hypot(d)].map(|scale| Self::new(sigma * scale))
    }

    /// Number of tap offsets on each side of the center in device pixels.
    pub fn radius(&self) -> usize {
        self.radius
    }

    /// Weights at offsets zero through the radius. Negative offsets mirror positive ones.
    pub fn weights(&self) -> &[f32] {
        self.wide
            .as_deref()
            .unwrap_or_else(|| &self.weights[..=self.radius])
    }

    fn new(sigma: f64) -> Self {
        Self::with_limit(sigma, Self::MAX_RADIUS)
    }

    fn with_limit(sigma: f64, limit: usize) -> Self {
        let radius = ((3.0 * sigma).ceil() as usize).min(limit);
        let mut inline = [0.0; Self::MAX_RADIUS + 1];
        let mut wide = (radius > Self::MAX_RADIUS).then(|| vec![0.; radius + 1].into_boxed_slice());
        let weights = wide.as_deref_mut().unwrap_or(&mut inline);
        weights[0] = 1.0;
        let mut sum = 1.0;
        for (i, tap) in weights[..=radius].iter_mut().enumerate().skip(1) {
            let weight = (-0.5 * (i as f64 / sigma).powi(2)).exp();
            *tap = weight as f32;
            sum += 2.0 * weight;
        }
        for tap in &mut weights[..=radius] {
            *tap /= sum as f32;
        }
        Self {
            weights: inline,
            wide,
            radius,
        }
    }
}

pub(super) fn validate_sigma(sigma: f64) -> Result<(), Error> {
    if sigma.is_finite() && sigma >= 0.0 {
        Ok(())
    } else {
        Err(Error::InvalidBlur)
    }
}
