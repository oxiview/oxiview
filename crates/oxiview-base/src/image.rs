//! Defines owned pixel buffers with validated dimensions and byte storage.

use std::sync::Arc;

/// Shared integer image dimensions in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelSize {
    /// Width in physical pixels; each adapter validates its own limits.
    pub width: u32,
    /// Height in physical pixels; zero dimensions can represent suspension.
    pub height: u32,
}

/// Owned row-major, straight (non-premultiplied) sRGB RGBA8 pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaImage {
    size: PixelSize,
    pixels: Arc<[u8]>,
    opaque: bool,
}
impl RgbaImage {
    /// Validates byte length and normalizes transparent pixels to zero RGB.
    ///
    /// # Errors
    /// Returns an error when the physical pixel count overflows the byte count or the buffer
    /// does not contain four bytes per pixel.
    pub fn new(size: PixelSize, mut pixels: Vec<u8>) -> Result<Self, crate::Error> {
        let len = u64::from(size.width)
            .checked_mul(u64::from(size.height))
            .and_then(|n| n.checked_mul(4));
        if len != Some(pixels.len() as u64) {
            return Err(crate::Error::InvalidImage);
        }
        let mut opaque = true;
        for pixel in pixels.as_chunks_mut::<4>().0 {
            opaque &= pixel[3] == u8::MAX;
            if let [r, g, b, 0] = pixel {
                *r = 0;
                *g = 0;
                *b = 0;
            }
        }
        Ok(Self {
            size,
            pixels: pixels.into(),
            opaque,
        })
    }

    /// Output width in pixels.
    pub fn width(&self) -> u32 {
        self.size.width
    }
    /// Output height in pixels.
    pub fn height(&self) -> u32 {
        self.size.height
    }
    /// Whether every pixel has full alpha, computed during normalization.
    #[must_use]
    pub fn is_opaque(&self) -> bool {
        self.opaque
    }
    /// Straight RGBA8 bytes, with transparent pixels normalized to zero RGB.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
}

/// Transfer function for premultiplied GPU texels. Alpha is always linear.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextureEncoding {
    /// RGB stores the sRGB encoding of premultiplied linear light.
    #[default]
    Srgb,
    /// RGB stores premultiplied linear light directly.
    Linear,
}

impl RgbaImage {
    /// Shared opaque checkerboard used when external content has no fallback.
    pub fn external_texture_placeholder() -> &'static Self {
        static IMAGE: std::sync::OnceLock<RgbaImage> = std::sync::OnceLock::new();
        IMAGE.get_or_init(|| {
            let mut pixels = Vec::with_capacity(32 * 32 * 4);
            for y in 0..32 {
                for x in 0..32 {
                    let shade = if x == 0 || y == 0 || x == 31 || y == 31 {
                        96
                    } else if (x / 4 + y / 4) % 2 == 0 {
                        156
                    } else {
                        196
                    };
                    pixels.extend_from_slice(&[shade, shade, shade, 255]);
                }
            }
            Self {
                size: PixelSize {
                    width: 32,
                    height: 32,
                },
                pixels: pixels.into(),
                opaque: true,
            }
        })
    }
}
