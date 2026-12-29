//! The browser publishes the same Aurora uniform block as the native presenter.
//! The canvas renderer owns all device-specific objects, including after loss.

use oxiview::{
    ExternalTexture, PixelSize, UiError, View,
    luminous::{AURORA_LIGHT_FIELD_WGSL, AuroraLightFieldSpec, LuminousAppearance},
    web::CanvasTexture,
    window::FrameTiming,
};
use oxiview_core::ExternalTextureSource;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const SIZE: PixelSize = PixelSize {
    width: 1440,
    height: 280,
};

pub(crate) type SharedAurora = Rc<RefCell<AuroraSurface>>;

pub(crate) struct AuroraSurface {
    spec: Rc<Cell<AuroraLightFieldSpec>>,
    source: Result<CanvasTexture, String>,
}

impl AuroraSurface {
    pub(crate) fn new(spec: Rc<Cell<AuroraLightFieldSpec>>, enabled: bool) -> Self {
        let source = if enabled {
            CanvasTexture::new(AURORA_LIGHT_FIELD_WGSL, SIZE, uniforms(spec.get()))
                .map_err(|error| error.to_string())
        } else {
            Err("The browser light field requires WebGPU".to_owned())
        };
        Self { spec, source }
    }

    pub(crate) fn mount_on(&self, view: View) -> View {
        match self.source.clone() {
            Ok(source) => view.bind_external_texture(Feed(source)),
            Err(error) => view.on_setup(move |_, _| Err(UiError::Style(error))),
        }
    }

    pub(crate) fn render_if_needed(&mut self) -> Result<(), String> {
        self.source
            .as_ref()
            .map_err(Clone::clone)?
            .update(uniforms(self.spec.get()));
        Ok(())
    }
}

struct Feed(CanvasTexture);

impl ExternalTextureSource for Feed {
    fn prepare(
        &mut self,
        _: PixelSize,
        _: Option<FrameTiming>,
    ) -> Result<ExternalTexture, UiError> {
        Ok(self.0.texture())
    }
}

fn uniforms(spec: AuroraLightFieldSpec) -> [u8; 32] {
    let fields = [
        spec.time_secs as f32,
        spec.pointer.0 as f32,
        spec.pointer.1 as f32,
        spec.accent_hue_deg as f32,
        SIZE.width as f32,
        SIZE.height as f32,
        if spec.appearance == LuminousAppearance::PorcelainLight {
            1.0
        } else {
            0.0
        },
        0.0,
    ];
    let mut bytes = [0; 32];
    for (chunk, field) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(fields) {
        chunk.copy_from_slice(&field.to_le_bytes());
    }
    bytes
}
