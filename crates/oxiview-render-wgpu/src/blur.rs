//! Filters local rectangles of premultiplied linear RGBA16F on the native GPU.

use crate::{PixelSize, vector::FORMAT};
use oxiview_scene::{BlendMode, GaussianKernel};
use wgpu::util::DeviceExt;

/// Integer device-pixel coordinates in the isolated compositing target.
#[derive(Clone, Copy)]
pub(super) struct Region {
    pub(super) x: u32,
    pub(super) y: u32,
    pub(super) size: PixelSize,
}

impl Region {
    pub(super) fn full(size: PixelSize) -> Self {
        Self { x: 0, y: 0, size }
    }
}

pub(super) enum Composite {
    Backdrop,
    Layer(BlendMode, f64),
}

impl Composite {
    fn parameters(&self) -> (u32, f32) {
        let Self::Layer(mode, opacity) = self else {
            return (7, 1.0);
        };
        let mode = match mode {
            BlendMode::Normal => 0,
            BlendMode::Multiply => 1,
            BlendMode::Screen => 2,
            BlendMode::Overlay => 3,
            BlendMode::Darken => 4,
            BlendMode::Lighten => 5,
            BlendMode::PlusLighter => 6,
        };
        (mode, *opacity as f32)
    }
}

pub(super) struct Filters {
    convolve: wgpu::ComputePipeline,
    composite: wgpu::ComputePipeline,
}

impl Filters {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("oxiview linear Gaussian filters"),
            source: wgpu::ShaderSource::Wgsl(include_str!("blur.wgsl").into()),
        });
        let pipeline = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        Self {
            convolve: pipeline("convolve"),
            composite: pipeline("composite"),
        }
    }

    pub(super) fn passes<'a>(
        &'a self,
        device: &'a wgpu::Device,
        encoder: &'a mut wgpu::CommandEncoder,
    ) -> Passes<'a> {
        Passes {
            filters: self,
            device,
            encoder,
        }
    }
}

pub(super) struct Passes<'a> {
    filters: &'a Filters,
    device: &'a wgpu::Device,
    encoder: &'a mut wgpu::CommandEncoder,
}

impl Passes<'_> {
    pub(super) fn gaussian(
        &mut self,
        source: &wgpu::Texture,
        region: Region,
        kernels: &[GaussianKernel; 2],
    ) -> wgpu::Texture {
        // The horizontal pass reads the original image in place. Its output only
        // needs the panel columns and the neighboring rows sampled vertically.
        tracing::trace!(
            width = region.size.width,
            height = region.size.height,
            radius_x = kernels[0].radius(),
            radius_y = kernels[1].radius(),
            "encoding linear Gaussian passes"
        );
        let halo = kernels[1].radius() as u32;
        let top = region.y.saturating_sub(halo);
        let bottom = (region.y + region.size.height + halo).min(source.height());
        let stripe = Region {
            x: region.x,
            y: top,
            size: PixelSize {
                width: region.size.width,
                height: bottom - top,
            },
        };
        let horizontal = self.convolve(source, stripe, [1, 0], &kernels[0]);
        let center = Region {
            x: 0,
            y: region.y - top,
            size: region.size,
        };
        self.convolve(&horizontal, center, [0, 1], &kernels[1])
    }

    fn convolve(
        &mut self,
        source: &wgpu::Texture,
        area: Region,
        axis: [u32; 2],
        kernel: &GaussianKernel,
    ) -> wgpu::Texture {
        let output = work_texture(self.device, area.size);
        let params = [area.x, area.y, axis[0], axis[1]]
            .into_iter()
            .chain(kernel.weights().iter().map(|weight| weight.to_bits()));
        self.dispatch(&self.filters.convolve, &output, source, params, &[]);
        output
    }

    pub(super) fn composite(
        &mut self,
        target: &wgpu::Texture,
        source: &wgpu::Texture,
        region: Region,
        mask: Option<&wgpu::Texture>,
        composition: Composite,
    ) {
        // Fully covered backdrop pixels replace the original RGBA, including
        // alpha. The second Gaussian pass already produced that exact texture.
        if mask.is_none() && matches!(composition, Composite::Backdrop) {
            self.copy_region(target, source, region);
            return;
        }
        let output = work_texture(self.device, region.size);
        let (mode, opacity) = composition.parameters();
        let params = [
            region.x,
            region.y,
            mode,
            u32::from(mask.is_some()),
            opacity.to_bits(),
            0,
        ];
        self.dispatch(
            &self.filters.composite,
            &output,
            source,
            params,
            &[target, mask.unwrap_or(source)],
        );
        self.copy_region(target, &output, region);
    }

    fn copy_region(&mut self, target: &wgpu::Texture, output: &wgpu::Texture, region: Region) {
        self.encoder.copy_texture_to_texture(
            output.as_image_copy(),
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d {
                    x: region.x,
                    y: region.y,
                    z: 0,
                },
                ..target.as_image_copy()
            },
            output.size(),
        );
    }

    fn dispatch(
        &mut self,
        pipeline: &wgpu::ComputePipeline,
        output: &wgpu::Texture,
        input: &wgpu::Texture,
        params: impl IntoIterator<Item = u32>,
        extra: &[&wgpu::Texture],
    ) {
        let bytes = params
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>();
        let buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("filter parameters"),
                contents: &bytes,
                usage: wgpu::BufferUsages::STORAGE,
            });
        let views = [input, output]
            .into_iter()
            .chain(extra.iter().copied())
            .map(|texture| texture.create_view(&Default::default()))
            .collect::<Vec<_>>();
        let bindings = views
            .iter()
            .enumerate()
            .map(|(i, view)| wgpu::BindGroupEntry {
                binding: i as u32 + 1,
                resource: wgpu::BindingResource::TextureView(view),
            })
            .chain([wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }])
            .collect::<Vec<_>>();
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("filter inputs"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &bindings,
        });
        let mut pass = self
            .encoder
            .begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(output.width().div_ceil(8), output.height().div_ceil(8), 1);
    }
}

pub(super) fn canvas(device: &wgpu::Device, size: PixelSize) -> wgpu::Texture {
    texture(
        device,
        size,
        wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC,
    )
}

fn work_texture(device: &wgpu::Device, size: PixelSize) -> wgpu::Texture {
    texture(
        device,
        size,
        wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
    )
}

fn texture(device: &wgpu::Device, size: PixelSize, usage: wgpu::TextureUsages) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("oxiview linear filter surface"),
        size: wgpu::Extent3d {
            width: size.width,
            height: size.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}
