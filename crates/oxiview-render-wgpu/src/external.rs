//! Generation-local texture registrations shared by window and offscreen composition.

use crate::{DeviceGeneration, GpuContext, GpuError, GpuTexture, PixelSize, process};
use oxiview_base::{ExternalTextureId, TextureEncoding};
use oxiview_scene::ExternalTexture;
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
    sync::{Arc, Mutex, Weak},
};

#[derive(Clone)]
pub(crate) struct Sample {
    pub(crate) texture: GpuTexture,
    pub(crate) view: wgpu::TextureView,
    pub(crate) encoding: TextureEncoding,
    revision: Arc<AtomicU64>,
}

pub(super) fn next_revision() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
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
            revision: Arc::new(AtomicU64::new(next_revision())),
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

pub(crate) struct Publication {
    pub(crate) revision: u64,
    pub(crate) sample: Option<Sample>,
}

impl FrameSource {
    fn promote(&self) -> Option<Publication> {
        match self {
            Self::Callback(sample) => {
                let sample = sample.upgrade()?;
                Some(Publication {
                    revision: sample.revision.load(Ordering::Acquire),
                    sample: Some(sample.as_ref().clone()),
                })
            }
            Self::Stream(stream) => Some(stream.upgrade()?.lock().ok()?.promote()),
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
    frame: RefCell<HashMap<ExternalTextureId, Option<Publication>>>,
}

impl Registry {
    pub(crate) fn new(generation: DeviceGeneration) -> Self {
        Self {
            generation,
            entries: HashMap::new(),
            frame: RefCell::default(),
        }
    }
    pub(crate) fn begin_frame(&mut self) {
        self.frame.get_mut().clear();
    }

    // Promotion and the version it describes are captured together for every pass.
    fn resolve<T>(
        &self,
        id: ExternalTextureId,
        read: impl FnOnce(&Publication) -> Option<T>,
    ) -> Option<T> {
        let mut frame = self.frame.borrow_mut();
        let publication = frame.entry(id).or_insert_with(|| {
            let mut publication = self.entries.get(&id)?.promote()?;
            publication.sample = publication
                .sample
                .filter(|sample| sample.texture.generation() == self.generation);
            Some(publication)
        });
        publication.as_ref().and_then(read)
    }

    pub(crate) fn revision(&self, id: ExternalTextureId) -> Option<u64> {
        self.resolve(id, |frame| Some(frame.revision))
    }

    pub(crate) fn promote(&self, id: ExternalTextureId) -> Option<Sample> {
        self.resolve(id, |frame| frame.sample.clone())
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
            let result = draw(&sample.texture);
            sample.revision.store(next_revision(), Ordering::Release);
            return result;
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
