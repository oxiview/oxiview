//! Defines the device-space Gaussian kernel shared by raster adapters.

use crate::Error;
use oxiview_base::Affine;

/// One symmetric, normalized convolution kernel in physical pixels.
#[derive(Clone, Debug)]
pub struct GaussianKernel {
    weights: [f32; Self::MAX_RADIUS + 1],
    radius: usize,
}

impl GaussianKernel {
    /// Maximum number of neighboring physical pixels sampled on either side.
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
        &self.weights[..=self.radius]
    }

    fn new(sigma: f64) -> Self {
        let mut weights = [0.0; Self::MAX_RADIUS + 1];
        weights[0] = 1.0;
        // Saturating float conversion also makes a collapsed axis an identity kernel.
        let radius = ((3.0 * sigma).ceil() as usize).min(Self::MAX_RADIUS);
        let mut sum = 1.0;
        for (i, tap) in weights[..=radius].iter_mut().enumerate().skip(1) {
            let weight = (-0.5 * (i as f64 / sigma).powi(2)).exp();
            *tap = weight as f32;
            sum += 2.0 * weight;
        }
        for tap in &mut weights[..=radius] {
            *tap /= sum as f32;
        }
        Self { weights, radius }
    }
}

pub(super) fn validate_sigma(sigma: f64) -> Result<(), Error> {
    if sigma.is_finite() && sigma >= 0.0 {
        Ok(())
    } else {
        Err(Error::InvalidBlur)
    }
}
