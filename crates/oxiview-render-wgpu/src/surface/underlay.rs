//! Application-paced presentation on a separately leased native layer.

use super::{FrameOutcome, NativeSurface, configure, create, validate_kind, with_surface_pool};
use crate::{DeviceGeneration, GpuContext, GpuError, PixelSize, process};
use oxiview_base::{NativeSurfaceHandle, NativeSurfaceLease, RgbaImage, UnderlayContent};

/// Independent presenter for one window's underlay. Dropping it releases the native lease.
pub struct UnderlaySurface {
    // The wgpu surface must drop before another producer can acquire the layer.
    surface: Option<NativeSurface>,
    configured: Option<(DeviceGeneration, PixelSize)>,
    content: UnderlayContent,
    lease: NativeSurfaceLease,
}

impl UnderlaySurface {
    /// Claims the layer on any producer thread. Configuration is deferred until layout has an extent.
    ///
    /// # Errors
    /// Returns WindowClosed, SurfaceInUse, or an unsupported native surface error.
    pub fn new(handle: NativeSurfaceHandle, content: UnderlayContent) -> Result<Self, GpuError> {
        validate_kind(handle.kind()).map_err(surface_error)?;
        if !matches!(
            handle.kind(),
            oxiview_base::NativeSurfaceKind::MacosMetalLayer
        ) {
            return Err(surface_error(crate::Error::UnsupportedSurface));
        }
        let lease = handle.try_acquire().ok_or_else(|| {
            if handle.is_valid() {
                GpuError::SurfaceInUse
            } else {
                GpuError::WindowClosed
            }
        })?;
        Ok(Self {
            surface: None,
            configured: None,
            content,
            lease,
        })
    }

    /// Reads the latest layout extent without entering the UI thread.
    pub fn physical_size(&self) -> PixelSize {
        self.content.physical_size()
    }

    /// Supplies straight-sRGB pixels for a CPU replay of this content.
    pub fn publish_fallback(&self, image: Option<RgbaImage>) {
        self.content.publish_fallback(image);
    }

    /// Acquires a drawable, encodes the application's commands, then submits and presents on
    /// the shared queue. Inspect the texture's format and the callback context's generation
    /// when building pipelines. Suspended or unavailable drawables do not invoke the callback.
    ///
    /// # Errors
    /// Reports a closed window, invalid extent, GPU failure or the callback's error.
    pub fn present(
        &mut self,
        context: &GpuContext,
        draw: impl FnOnce(&GpuContext, &wgpu::Texture) -> Result<wgpu::CommandBuffer, GpuError>,
    ) -> Result<FrameOutcome, GpuError> {
        with_surface_pool(|| self.present_frame(context, draw))
    }

    fn present_frame(
        &mut self,
        context: &GpuContext,
        draw: impl FnOnce(&GpuContext, &wgpu::Texture) -> Result<wgpu::CommandBuffer, GpuError>,
    ) -> Result<FrameOutcome, GpuError> {
        if !self.lease.handle().is_valid() {
            return Err(GpuError::WindowClosed);
        }
        let size = self.physical_size();
        if size.width == 0 || size.height == 0 {
            return Ok(FrameOutcome::Suspended);
        }
        let replacement;
        let active = if context.is_current() {
            context
        } else {
            replacement = context.current()?;
            &replacement
        };
        self.configure(active, size)?;
        let surface = self
            .surface
            .as_ref()
            .ok_or_else(|| GpuError::Surface("missing configured surface".into()))?;
        // FIFO acquisition and application encoding must not hold the process submission lock.
        use wgpu::CurrentSurfaceTexture as Acquired;
        let texture = match active
            .scoped(|| surface.get_current_texture())
            .map_err(surface_error)?
        {
            Acquired::Success(texture) => texture,
            Acquired::Suboptimal(texture) => {
                self.configured = None;
                texture
            }
            Acquired::Outdated | Acquired::Lost => {
                self.surface = None;
                self.configured = None;
                return Ok(FrameOutcome::Skipped);
            }
            Acquired::Occluded | Acquired::Timeout => return Ok(FrameOutcome::Skipped),
            other => {
                return Err(GpuError::Surface(format!(
                    "drawable acquisition: {other:?}"
                )));
            }
        };
        if !self.lease.handle().is_valid() {
            return Err(GpuError::WindowClosed);
        }
        let commands = active
            .scoped(|| draw(active, &texture.texture))
            .map_err(surface_error)??;
        let process = process::shared().lock().map_err(|_| GpuError::DeviceLost)?;
        active.check_current(&process)?;
        if !self.lease.handle().is_valid() {
            return Err(GpuError::WindowClosed);
        }
        if size != self.physical_size() {
            return Ok(FrameOutcome::Skipped);
        }
        let gpu = process.live_gpu().ok_or(GpuError::DeviceLost)?;
        super::scoped(gpu, || {
            gpu.queue.submit([commands]);
            gpu.queue.present(texture);
        })
        .map_err(surface_error)?;
        Ok(FrameOutcome::Presented)
    }

    fn configure(&mut self, context: &GpuContext, size: PixelSize) -> Result<(), GpuError> {
        let key = (context.generation(), size);
        if self.configured == Some(key) {
            return Ok(());
        }
        let state = process::shared().lock().map_err(|_| GpuError::DeviceLost)?;
        context.check_current(&state)?;
        let gpu = state.live_gpu().ok_or(GpuError::DeviceLost)?;
        if self.surface.is_none()
            || self
                .configured
                .is_none_or(|(generation, _)| generation != key.0)
        {
            self.surface = Some(create(&state.instance, &self.lease).map_err(surface_error)?);
        }
        let surface = self
            .surface
            .as_ref()
            .ok_or_else(|| GpuError::Surface("no native surface".into()))?;
        self.configured = None;
        configure(surface, &self.lease, gpu, size, true).map_err(surface_error)?;
        self.configured = Some(key);
        Ok(())
    }
}

fn surface_error(error: crate::Error) -> GpuError {
    match error {
        crate::Error::InvalidSize(size) => GpuError::InvalidTextureSize(size),
        crate::Error::DeviceLost(_) => GpuError::DeviceLost,
        other => GpuError::Surface(other.to_string()),
    }
}
