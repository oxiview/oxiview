//! Measures contrast between displayed RGBA8 pixels in an image-local selection.
//! Sampling borrows the snapshot or renderer's validated buffer on any thread.

use super::AuditError;
use super::contrast::{apca_contrast_lc, flatten_on_white, wcag_contrast_ratio};
use oxiview_base::{Color, Rect};
use std::{cmp::Reverse, collections::HashMap};

/// Borrowed row-major, straight sRGB RGBA8 pixels with dimensions in physical pixels.
/// Both [snapshot images](crate::RgbaImage) and [renderer images](oxiview_base::RgbaImage)
/// convert to this view without copying pixels.
#[derive(Clone, Copy, Debug)]
pub struct AuditImage<'a> {
    width: u32,
    height: u32,
    pixels: &'a [u8],
}

/// The most frequent displayed background and its highest-contrast foreground in a selection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegionContrast {
    /// Most frequent opaque displayed sRGB color in the selection.
    pub background: Color,
    /// Opaque displayed sRGB color with the largest WCAG ratio against the background.
    pub foreground: Color,
    /// WCAG relative luminance ratio from 1 through 21, inclusive.
    pub max_ratio: f64,
    /// Signed APCA Lc for the same pair, positive for dark text on a light background.
    pub apca_lc: f64,
}

impl<'a> From<&'a crate::RgbaImage> for AuditImage<'a> {
    fn from(image: &'a crate::RgbaImage) -> Self {
        Self {
            width: image.width(),
            height: image.height(),
            pixels: image.pixels(),
        }
    }
}

impl<'a> From<&'a oxiview_base::RgbaImage> for AuditImage<'a> {
    fn from(image: &'a oxiview_base::RgbaImage) -> Self {
        Self {
            width: image.width(),
            height: image.height(),
            pixels: image.pixels(),
        }
    }
}

/// Measures the maximum WCAG contrast against the region's most frequent color.
///
/// Supply a text or control selection in physical pixels relative to the image's top left.
/// The right and bottom edges are exclusive. Fractional bounds include every pixel they overlap.
/// Translucent pixels are composited independently onto white in linear light and rounded to
/// displayed sRGB8. Both color selection ties use the first occurrence in row-major order.
///
/// # Errors
///
/// Returns [`AuditError::InvalidBounds`] for non-finite, empty, reversed, or out-of-image bounds.
pub fn sample_region_contrast<'a>(
    image: impl Into<AuditImage<'a>>,
    bounds: Rect,
) -> Result<RegionContrast, AuditError> {
    let image = image.into();
    let mut frequencies = HashMap::new();
    for (position, pixel) in image.region_pixels(bounds)?.enumerate() {
        let color = displayed_rgb(*pixel);
        let (count, _) = frequencies.entry(color).or_insert((0_usize, position));
        *count += 1;
    }
    let (&background, _) = frequencies
        .iter()
        .max_by_key(|(_, (count, first))| (*count, Reverse(*first)))
        .ok_or(AuditError::InvalidBounds { bounds })?;
    let background = opaque_color(background);
    let mut foreground = background;
    let mut max_ratio = 1.0;
    let mut first_max = usize::MAX;
    for (rgb, (_, first)) in frequencies {
        let color = opaque_color(rgb);
        let ratio = wcag_contrast_ratio(color, background);
        if ratio > max_ratio || (ratio == max_ratio && first < first_max) {
            foreground = color;
            max_ratio = ratio;
            first_max = first;
        }
    }
    Ok(RegionContrast {
        background,
        foreground,
        max_ratio,
        apca_lc: apca_contrast_lc(foreground, background),
    })
}

/// Requires at least one displayed pixel to meet the inclusive WCAG threshold against the
/// sampled background. Use a tight selection around the intended text and its background.
///
/// # Errors
///
/// Returns an error for invalid physical pixel bounds, a threshold outside `1.0..=21.0`
/// (including NaN), or a measured maximum below the threshold.
pub fn assert_region_min_contrast<'a>(
    image: impl Into<AuditImage<'a>>,
    bounds: Rect,
    min_ratio: f64,
) -> Result<(), AuditError> {
    if !(1.0..=21.0).contains(&min_ratio) {
        return Err(AuditError::InvalidMinRatio { min_ratio });
    }
    let max_ratio = sample_region_contrast(image, bounds)?.max_ratio;
    if max_ratio < min_ratio {
        return Err(AuditError::InsufficientContrast {
            min_ratio,
            max_ratio,
        });
    }
    Ok(())
}

impl AuditImage<'_> {
    fn region_pixels(&self, bounds: Rect) -> Result<impl Iterator<Item = &[u8; 4]>, AuditError> {
        let edges @ [left, top, right, bottom] = bounds.edges();
        if !edges.into_iter().all(f64::is_finite)
            || left < 0.0
            || top < 0.0
            || right > f64::from(self.width)
            || bottom > f64::from(self.height)
            || left >= right
            || top >= bottom
        {
            return Err(AuditError::InvalidBounds { bounds });
        }
        // Both source types validate the byte length; a nonempty in-bounds row fits in usize.
        let left = left.floor() as usize * 4;
        let right = right.ceil() as usize * 4;
        let top = top.floor() as usize;
        let bottom = bottom.ceil() as usize;
        Ok(self
            .pixels
            .chunks_exact(self.width as usize * 4)
            .skip(top)
            .take(bottom - top)
            .flat_map(move |row| row[left..right].as_chunks::<4>().0))
    }
}

fn displayed_rgb([red, green, blue, alpha]: [u8; 4]) -> [u8; 3] {
    match alpha {
        0 => [255; 3],
        255 => [red, green, blue],
        _ => {
            let [r, g, b, _] =
                flatten_on_white(Color::from_rgba8(red, green, blue, alpha)).to_srgb();
            [r, g, b].map(|channel| (channel * 255.0).round() as u8)
        }
    }
}

fn opaque_color([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgba8(r, g, b, 255)
}

#[cfg(test)]
#[path = "region_tests.rs"]
mod tests;
