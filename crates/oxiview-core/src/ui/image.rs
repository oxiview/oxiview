//! Declarative images and alpha masks in the retained UI tree.

mod geometry;
mod mask;
mod retained;

use super::{View, node, text};
use oxiview_base::{Color, RgbaImage};
use oxiview_reactive::{ReactiveError, Signal, effect};
use oxiview_text::{TextStyle, TextSystem};
use std::{cell::RefCell, rc::Rc};

thread_local! {
    // A mask consumes the resolved text foreground, but has no glyphs. Keep the
    // empty label independent of application fonts and outstanding font-system borrows.
    static MASK_FONTS: Rc<RefCell<TextSystem>> = Rc::new(RefCell::new(TextSystem::without_system_fonts()));
}

/// How an image scales and positions inside its node's content box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageFit {
    /// Stretch independently on both axes to fill the content box.
    Fill,
    /// Scale uniformly so the entire image fits inside the content box, centered.
    #[default]
    Contain,
    /// Scale uniformly so the image completely covers the content box, centered and clipped.
    Cover,
    /// Like `Contain`, but never scale above the asset's intrinsic logical size.
    ScaleDown,
}

/// A declarative image with an intrinsic size in logical points.
#[must_use]
pub struct ImageView {
    source: RgbaImage,
    fit: ImageFit,
    scale: f64,
    tint: Option<Color>,
    binding: Option<Signal<RgbaImage>>,
}

/// Creates an image from straight-sRGB RGBA8 pixels, using one pixel per logical point.
/// The image contributes its natural size to layout. Its parent can constrain or stretch it.
///
/// ```
/// use oxiview_core::{ImageFit, image};
/// use oxiview_scene::{PixelSize, RgbaImage};
///
/// let source = RgbaImage::new(PixelSize { width: 2, height: 1 }, vec![255; 8])?;
/// let thumbnail = image(source).intrinsic_scale(2.0).fit(ImageFit::Cover).build();
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn image(source: RgbaImage) -> ImageView {
    ImageView {
        source,
        fit: ImageFit::default(),
        scale: 1.0,
        tint: None,
        binding: None,
    }
}

/// Draws the source alpha coverage with the node's resolved foreground.
/// The straight-sRGB `tint` supplies the fallback when no `text_color` is declared.
pub fn image_mask(mask: RgbaImage, tint: Color) -> ImageView {
    ImageView {
        tint: Some(tint),
        ..image(mask)
    }
}

impl View {
    /// Creates a declarative straight-sRGB image with intrinsic logical sizing.
    pub fn image(source: RgbaImage) -> ImageView {
        image(source)
    }

    /// Creates an alpha mask with a straight-sRGB fallback foreground.
    pub fn image_mask(mask: RgbaImage, tint: Color) -> ImageView {
        image_mask(mask, tint)
    }
}

impl ImageView {
    /// Selects scaling and alignment in the node-local logical content box.
    pub fn fit(mut self, fit: ImageFit) -> Self {
        self.fit = fit;
        self
    }

    /// Stretches the image along both content-box axes.
    pub fn fill(self) -> Self {
        self.fit(ImageFit::Fill)
    }

    /// Centers the entire image inside the content box.
    pub fn contain(self) -> Self {
        self.fit(ImageFit::Contain)
    }

    /// Centers and clips the image to cover the content box.
    pub fn cover(self) -> Self {
        self.fit(ImageFit::Cover)
    }

    /// Centers the image and limits enlargement to its intrinsic logical size.
    pub fn scale_down(self) -> Self {
        self.fit(ImageFit::ScaleDown)
    }

    /// Sets physical source pixels per logical point (2.0 for an @2x asset).
    /// Mounting rejects nonpositive, nonfinite, or unrepresentable sizes.
    pub fn intrinsic_scale(mut self, scale: f64) -> Self {
        self.scale = scale;
        self
    }

    /// Tracks a window-thread signal, replacing the source on the mounted image.
    pub fn bind_image(mut self, source: Signal<RgbaImage>) -> Self {
        self.binding = Some(source);
        self
    }

    /// Builds the retained view for styling, mounting, or composition.
    pub fn build(self) -> View {
        let host = match self.tint {
            Some(color) => text(
                String::new(),
                TextStyle {
                    color,
                    ..TextStyle::default()
                },
            )
            .text_system(MASK_FONTS.with(Rc::clone)),
            None => node(),
        };
        let view = host
            .child(retained::viewport())
            .on_setup(move |tree, id| tree.install_image(id, self.source, self.fit, self.scale));
        let Some(binding) = self.binding else {
            return view;
        };
        view.on_binding(move |id, sender| {
            effect(move || {
                let source = binding.get()?;
                sender
                    .update(id, move |tree| tree.set_image(id, source))
                    .map_err(|error| ReactiveError::User(error.to_string()))
            })
            .map_err(super::reactive_error)?;
            Ok(())
        })
    }
}

impl From<ImageView> for View {
    fn from(image: ImageView) -> Self {
        image.build()
    }
}
