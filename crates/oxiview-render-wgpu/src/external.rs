//! Generation-local texture registrations shared by window and offscreen composition.

use crate::{DeviceGeneration, GpuContext, GpuError, GpuTexture, PixelSize, process};
use oxiview_base::{ExternalTextureId, TextureEncoding};
use oxiview_scene::ExternalTexture;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, Weak},
};

#[derive(Clone)]
pub(crate) struct Sample {
    pub(crate) texture: GpuTexture,
    pub(crate) view: wgpu::TextureView,
    pub(crate) encoding: TextureEncoding,
}

impl Sample {
    pub(crate) fn allocate(
        ctx: &GpuContext,
        size: PixelSize,
        encoding: TextureEncoding,
    ) -> Result<Self, GpuError> {
        let format = match encoding {
            TextureEncoding::Srgb => wgpu::TextureFormat::Rgba8UnormSrgb,
            TextureEncoding::Linear => wgpu::TextureFormat::Rgba16Float,
        };
        let texture = ctx.create_texture(&wgpu::TextureDescriptor {
            label: Some("oxiview external texture"),
            size: wgpu::Extent3d {
                width: size.width,
                height: size.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })?;
        let view = texture.sampling_view(ctx, encoding)?;
        Ok(Self {
            texture,
            view,
            encoding,
        })
    }
}

impl GpuTexture {
    /// Creates a filterable, premultiplied linear RGBA sampling view. For sRGB,
    /// store the sRGB encoding of each already-premultiplied linear RGB channel.
    /// Alpha always stores linear coverage. Alternate 8-bit views must be enabled
    /// in the creating descriptor. Linear 32-bit float sampling needs FLOAT32_FILTERABLE.
    ///
    /// # Errors
    /// Returns a generation, usage, size or incompatible view format error.
    pub fn sampling_view(
        &self,
        ctx: &GpuContext,
        encoding: TextureEncoding,
    ) -> Result<wgpu::TextureView, GpuError> {
        ctx.validate_texture(self)?;
        use wgpu::TextureFormat as F;
        let base = self.format().remove_srgb_suffix();
        let format = match (base, encoding) {
            (F::Rgba8Unorm | F::Bgra8Unorm, TextureEncoding::Srgb) => base.add_srgb_suffix(),
            (F::Rgba8Unorm | F::Bgra8Unorm | F::Rgba16Float, TextureEncoding::Linear) => base,
            (F::Rgba32Float, TextureEncoding::Linear)
                if ctx.features().contains(wgpu::Features::FLOAT32_FILTERABLE) =>
            {
                base
            }
            _ => {
                return Err(GpuError::Texture(format!(
                    "incompatible external texture format {base:?} for {encoding:?}"
                )));
            }
        };
        let texture = self.texture();
        if !texture
            .usage()
            .contains(wgpu::TextureUsages::TEXTURE_BINDING)
            || texture.dimension() != wgpu::TextureDimension::D2
            || texture.depth_or_array_layers() != 1
            || texture.sample_count() != 1
        {
            return Err(GpuError::Texture(
                "external texture requires a sampleable single-sample 2D image".into(),
            ));
        }
        self.create_view_for(
            ctx,
            &wgpu::TextureViewDescriptor {
                format: Some(format),
                dimension: Some(wgpu::TextureViewDimension::D2),
                usage: Some(wgpu::TextureUsages::TEXTURE_BINDING),
                ..Default::default()
            },
        )
    }
}

pub(crate) enum FrameSource {
    Callback(Weak<Sample>),
    Stream(Weak<Mutex<crate::triple_buffer::Stream>>),
}

impl FrameSource {
    fn promote(&self) -> Option<Sample> {
        match self {
            Self::Callback(sample) => Some(sample.upgrade()?.as_ref().clone()),
            Self::Stream(stream) => stream.upgrade()?.lock().ok()?.promote(),
        }
    }

    fn is_live(&self) -> bool {
        match self {
            Self::Callback(sample) => sample.strong_count() != 0,
            Self::Stream(stream) => stream.strong_count() != 0,
        }
    }
}

pub(crate) struct Registry {
    generation: DeviceGeneration,
    entries: HashMap<ExternalTextureId, FrameSource>,
}

impl Registry {
    pub(crate) fn new(generation: DeviceGeneration) -> Self {
        Self {
            generation,
            entries: HashMap::new(),
        }
    }
    pub(crate) fn promote(&self, id: ExternalTextureId) -> Option<Sample> {
        let sample = self.entries.get(&id)?.promote()?;
        (sample.texture.generation() == self.generation).then_some(sample)
    }
}

pub(crate) fn register(
    ctx: &GpuContext,
    id: ExternalTextureId,
    source: FrameSource,
) -> Result<(), GpuError> {
    let mut process = process::shared().lock().map_err(|_| GpuError::DeviceLost)?;
    ctx.check_current(&process)?;
    let registry = &mut process.gpu.as_mut().ok_or(GpuError::DeviceLost)?.external;
    registry.entries.retain(|_, source| source.is_live());
    registry.entries.insert(id, source);
    Ok(())
}

/// Window-thread render target that follows the physical extent and device generation.
pub struct FrameTextureTarget {
    external: ExternalTexture,
    current: Option<Arc<Sample>>,
}

impl FrameTextureTarget {
    /// Allocates an identity. GPU storage is allocated on the first frame.
    pub fn new(encoding: TextureEncoding) -> Self {
        Self {
            external: ExternalTexture::new(ExternalTextureId::allocate(), encoding),
            current: None,
        }
    }

    /// Scene description retained by this target.
    pub fn external(&self) -> &ExternalTexture {
        &self.external
    }

    /// Draws premultiplied texels during the frame turn. Submit all writes on
    /// the shared queue before returning. A resized or replaced target becomes
    /// visible to composition after a successful callback.
    ///
    /// # Errors
    /// Returns the allocation, device or callback error.
    pub fn draw(
        &mut self,
        ctx: &GpuContext,
        size: PixelSize,
        draw: impl FnOnce(&GpuTexture) -> Result<(), GpuError>,
    ) -> Result<(), GpuError> {
        if let Some(sample) = &self.current
            && sample.texture.generation() == ctx.generation()
            && sample.texture.size() == size
        {
            ctx.validate_texture(&sample.texture)?;
            return draw(&sample.texture);
        }
        let sample = Arc::new(Sample::allocate(ctx, size, self.external.encoding)?);
        draw(&sample.texture)?;
        register(
            ctx,
            self.external.id,
            FrameSource::Callback(Arc::downgrade(&sample)),
        )?;
        self.current = Some(sample);
        Ok(())
    }
}
