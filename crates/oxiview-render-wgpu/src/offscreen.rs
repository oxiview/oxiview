//! Persistent offscreen output for synchronous, readback-free frame rendering.

use crate::{DeviceGeneration, Error, PixelSize, RenderContext, device, process, surface};
use oxiview_scene::{NodeId, Scene};

/// An exclusively owned sRGB output texture on the shared device.
pub struct OffscreenTarget {
    context: RenderContext,
    size: PixelSize,
    generation: DeviceGeneration,
    texture: wgpu::Texture,
}

impl RenderContext {
    /// Allocates an offscreen output at the requested size in physical pixels.
    ///
    /// # Errors
    /// Returns an error for unsupported dimensions, device loss or allocation failure.
    pub fn create_offscreen_target(&self, size: PixelSize) -> Result<OffscreenTarget, Error> {
        let process = process::active(&self.process, None).map_err(Error::initialization)?;
        let generation = process
            .generation
            .ok_or_else(|| Error::DeviceLost("missing generation".into()))?;
        let gpu = process
            .live_gpu()
            .ok_or_else(|| Error::DeviceLost("missing device".into()))?;
        if !surface::validate_size(size, gpu.device.limits().max_texture_dimension_2d)? {
            return Err(Error::InvalidSize(size));
        }
        let texture = device::scoped(&gpu.device, &gpu.lost, || {
            gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("oxiview persistent offscreen output"),
                size: device::extent(size),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Bgra8UnormSrgb,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
        })?;
        Ok(OffscreenTarget {
            context: self.clone(),
            size,
            generation,
            texture,
        })
    }
}

impl OffscreenTarget {
    /// Encodes the scene and waits for this frame's final blit to complete on the GPU.
    ///
    /// # Errors
    /// Returns an error for invalid scene content, GPU failure or a 30-second timeout.
    /// Recreate this target if the shared device generation changes.
    pub fn render_and_wait(&mut self, scene: &Scene, root: NodeId) -> Result<(), Error> {
        let encoded = scene
            .encode(root)
            .map_err(|e| Error::SceneEncoding(e.to_string()))?;
        let mut process =
            process::active(&self.context.process, None).map_err(Error::initialization)?;
        if process.generation != Some(self.generation) {
            return Err(Error::DeviceLost(
                "offscreen target belongs to a previous device".into(),
            ));
        }
        let gpu = process
            .gpu
            .as_mut()
            .ok_or_else(|| Error::DeviceLost("missing device".into()))?;
        let result = gpu.render_and_wait(&encoded, self.size, &self.texture);
        if matches!(result, Err(Error::DeviceLost(_))) {
            process.lose_device();
        }
        result
    }
}
