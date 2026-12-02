//! Retains the straight-sRGB image produced from a mask's alpha and the resolved node ink.

use crate::UiError;
use oxiview_base::{Color, PixelSize, RgbaImage};

#[derive(Default)]
pub(super) struct MaskCache {
    entry: Option<TintedMask>,
}

impl MaskCache {
    pub(super) fn resolve(&mut self, mask: &RgbaImage, tint: Color) -> Result<RgbaImage, UiError> {
        let channels = tint.to_srgb();
        let tint_bits = channels.map(f32::to_bits);
        if let Some(entry) = &self.entry
            && entry.tint_bits == tint_bits
            && entry.mask == *mask
        {
            return Ok(entry.image.clone());
        }

        let [red, green, blue, alpha] = channels;
        let [r, g, b] = [red, green, blue].map(|channel| (channel * 255.0).round() as u8);
        let opacity = alpha.clamp(0.0, 1.0);
        let mut pixels = Vec::with_capacity(mask.pixels().len());
        for &[_, _, _, coverage] in mask.pixels().as_chunks::<4>().0 {
            let a = (f32::from(coverage) * opacity).round() as u8;
            pixels.extend_from_slice(&[r, g, b, a]);
        }
        let size = PixelSize {
            width: mask.width(),
            height: mask.height(),
        };
        let image =
            RgbaImage::new(size, pixels).map_err(|error| UiError::View(error.to_string()))?;
        self.entry = Some(TintedMask {
            mask: mask.clone(),
            tint_bits,
            image: image.clone(),
        });
        Ok(image)
    }
}

struct TintedMask {
    mask: RgbaImage,
    tint_bits: [u32; 4],
    image: RgbaImage,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_cache_reuses_pixels_until_ink_or_source_changes() {
        let size = PixelSize {
            width: 2,
            height: 1,
        };
        let source = RgbaImage::new(size, vec![80, 20, 10, 128, 0, 0, 0, 0]).unwrap();
        let ink = Color::from_rgba8(10, 20, 30, 128);
        let mut cache = MaskCache::default();
        let first = cache.resolve(&source, ink).unwrap();
        assert_eq!(first.pixels(), &[10, 20, 30, 64, 0, 0, 0, 0]);
        let same = cache.resolve(&source, ink).unwrap();
        assert!(std::ptr::eq(first.pixels(), same.pixels()));

        let opaque = Color::from_rgba8(60, 70, 80, 255);
        let recolored = cache.resolve(&source, opaque).unwrap();
        assert_eq!(recolored.pixels(), &[60, 70, 80, 128, 0, 0, 0, 0]);
        let replacement = RgbaImage::new(size, vec![30, 20, 10, 0, 0, 0, 0, 255]).unwrap();
        let remasked = cache.resolve(&replacement, opaque).unwrap();
        assert_eq!(remasked.pixels(), &[0, 0, 0, 0, 60, 70, 80, 255]);
    }
}
