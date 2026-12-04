//! Renderer-independent description of external image content.

use oxiview_base::{ExternalTextureId, RgbaImage, TextureEncoding};

/// A producer's texture and the straight-sRGB image used while it is unavailable.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct ExternalTexture {
    /// Identity shared with the producer.
    pub id: ExternalTextureId,
    /// Transfer function of the premultiplied GPU texels.
    pub encoding: TextureEncoding,
    /// Optional straight-sRGB pixels for CPU or missing GPU content.
    pub fallback: Option<RgbaImage>,
}

impl ExternalTexture {
    /// References an external texture with a deterministic default placeholder.
    pub fn new(id: ExternalTextureId, encoding: TextureEncoding) -> Self {
        Self {
            id,
            encoding,
            fallback: None,
        }
    }

    /// Supplies the application image for CPU and missing GPU frames.
    pub fn with_fallback(mut self, fallback: RgbaImage) -> Self {
        self.fallback = Some(fallback);
        self
    }

    /// Resolves the fallback shared by every renderer.
    pub fn fallback_image(&self) -> &RgbaImage {
        self.fallback
            .as_ref()
            .map_or_else(|| RgbaImage::external_texture_placeholder(), |image| image)
    }
}
