//! Filters local rectangles of premultiplied linear RGBA16F on the native GPU.

mod accelerated;
use crate::{PixelSize, vector::FORMAT};
pub(super) use accelerated::Pane;
use oxiview_scene::{BlendMode, GaussianKernel};
use wgpu::util::DeviceExt;

#[cfg(all(feature = "blur-profile", not(target_arch = "wasm32")))]
use crate::profile::{Stage, begin};
#[cfg(not(all(feature = "blur-profile", not(target_arch = "wasm32"))))]
#[derive(Clone, Copy)]
enum Stage {
    Horizontal,
    Vertical,
    Composite,
    Down,
    Up,
}
#[cfg(not(all(feature = "blur-profile", not(target_arch = "wasm32"))))]
fn begin(encoder: &mut wgpu::CommandEncoder, _: Stage) -> wgpu::ComputePass<'_> {
    encoder.begin_compute_pass(&Default::default())
}

/// Integer device-pixel coordinates in the isolated compositing target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    Fade([f32; 3]),
    Mask([u32; 2]),
    Layer(BlendMode, f64),
}

impl Composite {
    fn parameters(&self) -> (u32, f32) {
        let (mode, opacity) = match self {
            Self::Backdrop => return (7, 1.),
            Self::Fade(_) => return (8, 1.),
            Self::Mask(_) => return (0, 1.),
            Self::Layer(mode, opacity) => (mode, opacity),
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
    tiled: wgpu::ComputePipeline,
    accelerated: std::sync::OnceLock<accelerated::Pipelines>,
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
            tiled: pipeline("tiled"),
            accelerated: Default::default(),
        }
    }

    pub(super) fn passes<'a>(
        &'a self,
        device: &'a wgpu::Device,
        encoder: &'a mut wgpu::CommandEncoder,
        scratch: &'a mut Pool,
    ) -> Passes<'a> {
        Passes {
            filters: self,
            device,
            encoder,
            scratch,
        }
    }
}

pub(super) struct Passes<'a> {
    filters: &'a Filters,
    device: &'a wgpu::Device,
    encoder: &'a mut wgpu::CommandEncoder,
    scratch: &'a mut Pool,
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
        let output = self.convolve(&horizontal, center, [0, 1], &kernels[1]);
        self.scratch.release(horizontal);
        output
    }

    fn convolve(
        &mut self,
        source: &wgpu::Texture,
        area: Region,
        axis: [u32; 2],
        kernel: &GaussianKernel,
    ) -> wgpu::Texture {
        let output = self.scratch.work(self.device, area.size);
        let params = [area.x, area.y, axis[0], axis[1]]
            .into_iter()
            .chain(kernel.weights().iter().map(|weight| weight.to_bits()));
        let tiled = (24..=64).contains(&kernel.radius());
        let pipeline = if tiled {
            &self.filters.tiled
        } else {
            &self.filters.convolve
        };
        self.dispatch(
            (
                pipeline,
                if axis[0] == 1 {
                    Stage::Horizontal
                } else {
                    Stage::Vertical
                },
            ),
            &output,
            source,
            params,
            &[],
        );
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
        let output = self.scratch.work(self.device, region.size);
        let (mode, opacity) = composition.parameters();
        let origin = if let Composite::Mask(origin) = composition {
            origin
        } else {
            [0; 2]
        };
        let tint = match composition {
            Composite::Fade(color) => color.map(f32::to_bits),
            _ => [0; 3],
        };
        let params = [
            region.x,
            region.y,
            mode,
            u32::from(mask.is_some()),
            opacity.to_bits(),
            0,
            origin[0],
            origin[1],
            tint[0],
            tint[1],
            tint[2],
            0,
        ];
        self.dispatch(
            (&self.filters.composite, Stage::Composite),
            &output,
            source,
            params,
            &[target, mask.unwrap_or(source)],
        );
        self.copy_region(target, &output, region);
        self.scratch.release(output);
    }

    fn copy_region(&mut self, target: &wgpu::Texture, output: &wgpu::Texture, region: Region) {
        #[cfg(all(feature = "blur-profile", not(target_arch = "wasm32")))]
        crate::profile::copied(region.size);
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
        (pipeline, stage): (&wgpu::ComputePipeline, Stage),
        output: &wgpu::Texture,
        input: &wgpu::Texture,
        params: impl IntoIterator<Item = u32>,
        extra: &[&wgpu::Texture],
    ) {
        let bytes = params
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>();
        let buffer = self.scratch.parameters(self.device, bytes);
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
        let mut pass = begin(self.encoder, stage);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        if pipeline == &self.filters.tiled {
            let (length, rows) = match stage {
                Stage::Horizontal => (output.width(), output.height()),
                _ => (output.height(), output.width()),
            };
            pass.dispatch_workgroups(length.div_ceil(128), rows, 1);
        } else {
            pass.dispatch_workgroups(output.width().div_ceil(16), output.height().div_ceil(4), 1);
        }
    }
}

fn attachment() -> wgpu::TextureUsages {
    wgpu::TextureUsages::RENDER_ATTACHMENT
        | wgpu::TextureUsages::COPY_DST
        | wgpu::TextureUsages::COPY_SRC
}

pub(super) fn canvas(device: &wgpu::Device, size: PixelSize) -> wgpu::Texture {
    texture(device, size, attachment())
}

/// Exact extents preserve sampling at texture edges. Command order allows
/// recycling after the last encoded read, even before the queue completes.
#[derive(Default)]
pub(super) struct Pool {
    free: Vec<wgpu::Texture>,
    bindings: std::collections::HashMap<accelerated::BindingKey, wgpu::BindGroup>,
    uniforms: std::collections::HashMap<Vec<u8>, wgpu::Buffer>,
    pub(crate) bytes: u64,
    #[cfg(test)]
    pub(crate) allocations: usize,
}

impl Pool {
    const BUDGET: u64 = 64 << 20;

    // Immutable bindings stay valid across outstanding submissions. Bound
    // residency even for continuously changing position or blur parameters.
    fn parameters(&mut self, device: &wgpu::Device, bytes: Vec<u8>) -> wgpu::Buffer {
        if let Some(buffer) = self.uniforms.get(&bytes) {
            return buffer.clone();
        }
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("filter parameters"),
            contents: &bytes,
            usage: wgpu::BufferUsages::STORAGE,
        });
        if bytes.len() <= 512 {
            if self.uniforms.len() >= 192 {
                self.bindings.clear();
                self.uniforms.clear();
            }
            self.uniforms.insert(bytes, buffer.clone());
        }
        buffer
    }

    pub(super) fn canvas(&mut self, device: &wgpu::Device, size: PixelSize) -> wgpu::Texture {
        self.acquire(device, size, attachment())
    }

    fn work(&mut self, device: &wgpu::Device, size: PixelSize) -> wgpu::Texture {
        self.acquire(
            device,
            size,
            wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
        )
    }

    fn acquire(
        &mut self,
        device: &wgpu::Device,
        size: PixelSize,
        usage: wgpu::TextureUsages,
    ) -> wgpu::Texture {
        if let Some(index) = self.free.iter().rposition(|texture| {
            texture.width() == size.width
                && texture.height() == size.height
                && texture.usage().contains(usage)
        }) {
            let target = self.free.remove(index);
            self.bytes -= bytes(&target);
            return target;
        }
        #[cfg(test)]
        {
            self.allocations += 1;
        }
        texture(device, size, usage)
    }

    pub(super) fn release(&mut self, texture: wgpu::Texture) {
        let cost = bytes(&texture);
        // Drop bindings before evicting an intermediate so they cannot
        // extend the lifetime of textures beyond the pool budget.
        if cost + self.bytes > Self::BUDGET || self.free.len() >= 64 {
            self.bindings.clear();
        }
        if cost > Self::BUDGET {
            return;
        }
        while self.bytes + cost > Self::BUDGET || self.free.len() >= 64 {
            self.bytes -= bytes(&self.free.remove(0));
        }
        self.bytes += cost;
        self.free.push(texture);
    }
}

fn bytes(texture: &wgpu::Texture) -> u64 {
    u64::from(texture.width()) * u64::from(texture.height()) * 8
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
