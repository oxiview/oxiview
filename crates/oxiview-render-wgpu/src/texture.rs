//! Generation-stamped textures and checked access for scene sampling.

use crate::{
    DeviceGeneration, GpuContext, GpuError, PixelSize, Process, device::block_on, process,
};

/// A Send + Sync texture owned by one generation of the shared device.
#[derive(Clone, Debug)]
pub struct GpuTexture {
    texture: wgpu::Texture,
    generation: DeviceGeneration,
}

impl GpuContext {
    /// Creates a texture in physical pixels on the held device.
    ///
    /// # Errors
    /// Returns an error for a lost context, empty extent or invalid descriptor.
    pub fn create_texture(
        &self,
        desc: &wgpu::TextureDescriptor<'_>,
    ) -> Result<GpuTexture, GpuError> {
        let state = process::shared().lock().map_err(|_| GpuError::DeviceLost)?;
        self.check_current(&state)?;
        check_size(desc.size)?;
        let texture = checked(self.device(), || self.device().create_texture(desc))?;
        Ok(GpuTexture {
            texture,
            generation: self.generation(),
        })
    }

    /// Stamps a raw texture created with this handle's `device()`. Keep the creating
    /// context alongside the raw texture until adoption, including across device loss.
    ///
    /// # Errors
    /// Returns an error if the context is obsolete, the extent is empty or wgpu rejects the resource.
    pub fn adopt_texture(&self, texture: wgpu::Texture) -> Result<GpuTexture, GpuError> {
        let state = process::shared().lock().map_err(|_| GpuError::DeviceLost)?;
        self.check_current(&state)?;
        check_size(texture.size())?;
        // Raw wgpu textures carry no public device ID. Finishing a native encoder
        // checks device ownership without sampling the texture or submitting work.
        checked(self.device(), || {
            let mut encoder = self.device().create_command_encoder(&Default::default());
            encoder.transition_resources(
                std::iter::empty(),
                std::iter::once(wgpu::TextureTransition {
                    texture: &texture,
                    selector: None,
                    state: wgpu::TextureUses::RESOURCE,
                }),
            );
            drop(encoder.finish());
        })?;
        Ok(GpuTexture {
            texture,
            generation: self.generation(),
        })
    }

    /// Checks a texture against the active generation on any thread.
    ///
    /// # Errors
    /// Returns the two generations for an obsolete texture, or a device loss error for a lost context.
    pub fn validate_texture(&self, texture: &GpuTexture) -> Result<(), GpuError> {
        let state = process::shared().lock().map_err(|_| GpuError::DeviceLost)?;
        texture.validate(&state)?;
        self.check_current(&state)
    }
}

impl GpuTexture {
    /// Returns the underlying wgpu texture for raw device operations.
    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }
    /// Generation of the device that created the texture.
    pub fn generation(&self) -> DeviceGeneration {
        self.generation
    }
    /// Width and height of the base mip level in physical pixels.
    pub fn size(&self) -> PixelSize {
        PixelSize {
            width: self.texture.width(),
            height: self.texture.height(),
        }
    }
    /// Storage format of this texture.
    pub fn format(&self) -> wgpu::TextureFormat {
        self.texture.format()
    }

    /// Creates a view while holding the same process lock used for device replacement.
    ///
    /// # Errors
    /// Returns an error for a stale texture, lost context or invalid view descriptor.
    pub fn create_view_for(
        &self,
        context: &GpuContext,
        desc: &wgpu::TextureViewDescriptor<'_>,
    ) -> Result<wgpu::TextureView, GpuError> {
        let state = process::shared().lock().map_err(|_| GpuError::DeviceLost)?;
        self.validate(&state)?;
        context.check_current(&state)?;
        checked(context.device(), || self.texture.create_view(desc))
    }

    pub(crate) fn validate(&self, state: &Process) -> Result<(), GpuError> {
        let current_generation = state.generation.ok_or(GpuError::DeviceLost)?;
        if self.generation != current_generation {
            return Err(GpuError::StaleGeneration {
                texture_generation: self.generation,
                current_generation,
            });
        }
        state.live_gpu().map(|_| ()).ok_or(GpuError::DeviceLost)
    }
}

fn check_size(extent: wgpu::Extent3d) -> Result<(), GpuError> {
    if extent.width == 0 || extent.height == 0 || extent.depth_or_array_layers == 0 {
        return Err(GpuError::InvalidTextureSize(PixelSize {
            width: extent.width,
            height: extent.height,
        }));
    }
    Ok(())
}

fn checked<T>(device: &wgpu::Device, operation: impl FnOnce() -> T) -> Result<T, GpuError> {
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let result = operation();
    if let Some(error) = [
        block_on(internal.pop()),
        block_on(memory.pop()),
        block_on(validation.pop()),
    ]
    .into_iter()
    .flatten()
    .next()
    {
        return Err(GpuError::Texture(error.to_string()));
    }
    Ok(result)
}
