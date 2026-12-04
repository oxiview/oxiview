//! Window-sized render attachments reused across submissions on the same device.
use super::{PixelSize, extent, vector};

#[derive(Default)]
pub(super) struct Scratch {
    linear: Option<wgpu::Texture>,
    readback_target: Option<wgpu::Texture>,
}

impl Scratch {
    pub(super) fn linear(&mut self, device: &wgpu::Device, size: PixelSize) -> &wgpu::Texture {
        scratch(
            &mut self.linear,
            device,
            &wgpu::TextureDescriptor {
                label: Some("oxiview Vello linear color"),
                size: extent(size),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: vector::FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
        )
    }

    pub(super) fn readback(&mut self, device: &wgpu::Device, size: PixelSize) -> &wgpu::Texture {
        scratch(
            &mut self.readback_target,
            device,
            &wgpu::TextureDescriptor {
                label: Some("oxiview straight sRGB readback"),
                size: extent(size),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            },
        )
    }
}
fn scratch<'a>(
    slot: &'a mut Option<wgpu::Texture>,
    device: &wgpu::Device,
    descriptor: &wgpu::TextureDescriptor<'_>,
) -> &'a wgpu::Texture {
    if slot
        .as_ref()
        .is_some_and(|texture| texture.size() != descriptor.size)
    {
        *slot = None;
    }
    slot.get_or_insert_with(|| device.create_texture(descriptor))
}
