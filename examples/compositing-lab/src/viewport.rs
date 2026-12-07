//! Layout-sized external texture with matching software projection for virtual displays.

use crate::{
    Result,
    drawing::Renderer,
    minerals::{self, Camera},
};
use oxiview::{
    ExternalTexture, ExternalTextureId, PixelSize, TextureEncoding, UiError, View,
    gpu::FrameTexture, window::FrameTiming,
};
use oxiview_core::ExternalTextureSource;
use std::{cell::Cell, rc::Rc};

pub(crate) fn texture(native: bool, camera: Rc<Cell<Camera>>, view: View) -> Result<View> {
    if native {
        let fallback = minerals::fallback(
            camera.get(),
            PixelSize {
                width: 480,
                height: 240,
            },
        )?;
        let mut renderer = Renderer::default();
        Ok(
            FrameTexture::new(TextureEncoding::Srgb, move |ctx, target, _| {
                ctx.queue()
                    .submit([renderer.draw(ctx, target.texture(), camera.get())]);
                Ok(())
            })
            .with_fallback(fallback)
            .mount(view),
        )
    } else {
        Ok(view.bind_external_texture(Software {
            camera,
            last: None,
            texture: ExternalTexture::new(ExternalTextureId::allocate(), TextureEncoding::Srgb),
        }))
    }
}

struct Software {
    camera: Rc<Cell<Camera>>,
    last: Option<(Camera, PixelSize)>,
    texture: ExternalTexture,
}

impl ExternalTextureSource for Software {
    fn prepare(
        &mut self,
        size: PixelSize,
        _: Option<FrameTiming>,
    ) -> std::result::Result<ExternalTexture, UiError> {
        let camera = self.camera.get();
        if self.last != Some((camera, size)) {
            self.texture.fallback = Some(
                minerals::fallback(camera, size)
                    .map_err(|e| UiError::ExternalTexture(e.to_string()))?,
            );
            self.last = Some((camera, size));
        }
        Ok(self.texture.clone())
    }
}
