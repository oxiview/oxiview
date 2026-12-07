//! Shared-device mesh pass for the embedded texture and the independent presenter.

use crate::minerals::{self, BACKGROUND, Camera};
use oxiview::{
    Color,
    gpu::{DeviceGeneration, GpuContext, wgpu},
};
use wgpu::util::DeviceExt;

#[derive(Default)]
pub(crate) struct Renderer(Option<Pass>);

struct Pass {
    generation: DeviceGeneration,
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    vertices: wgpu::Buffer,
    count: u32,
    uniform: wgpu::Buffer,
    binding: wgpu::BindGroup,
    depth: wgpu::Texture,
}

impl Renderer {
    pub(crate) fn draw(
        &mut self,
        ctx: &GpuContext,
        texture: &wgpu::Texture,
        camera: Camera,
    ) -> wgpu::CommandBuffer {
        let device = ctx.device();
        if self
            .0
            .as_ref()
            .is_some_and(|p| p.generation != ctx.generation() || p.format != texture.format())
        {
            self.0 = None;
        }
        let pass = self.0.get_or_insert_with(|| Pass::new(ctx, texture));
        if pass.depth.size() != texture.size() {
            pass.depth = depth(device, texture.size());
        }
        let srgb = texture.format().is_srgb();
        let data = [
            camera.yaw,
            camera.pitch,
            texture.width() as f32 / texture.height().max(1) as f32,
            f32::from(srgb),
        ];
        ctx.queue()
            .write_buffer(&pass.uniform, 0, data.map(f32::to_le_bytes).as_flattened());
        let color_view = texture.create_view(&Default::default());
        let depth_view = pass.depth.create_view(&Default::default());
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut render = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Mineral field"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(background(srgb)),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        render.set_pipeline(&pass.pipeline);
        render.set_bind_group(0, &pass.binding, &[]);
        render.set_vertex_buffer(0, pass.vertices.slice(..));
        render.draw(0..pass.count, 0..1);
        drop(render);
        encoder.finish()
    }
}

fn background(srgb: bool) -> wgpu::Color {
    let [r, g, b] = BACKGROUND;
    let color = Color::from_rgba8(r, g, b, 255);
    let [r, g, b, a] = if srgb {
        color.to_linear()
    } else {
        color.to_srgb()
    }
    .map(f64::from);
    wgpu::Color { r, g, b, a }
}

impl Pass {
    fn new(ctx: &GpuContext, target: &wgpu::Texture) -> Self {
        let device = ctx.device();
        let faces = minerals::faces();
        let count = (faces.len() * 3) as u32;
        let mut bytes = Vec::with_capacity(count as usize * 24);
        for face in faces {
            for point in face.points {
                for v in point
                    .into_iter()
                    .chain(face.color.map(|c| f32::from(c) / 255.))
                {
                    bytes.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Basalt and crystal facets"),
            contents: &bytes,
            usage: wgpu::BufferUsages::VERTEX,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Orbit camera"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let pipeline = pipeline(device, target.format());
        let binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Self {
            generation: ctx.generation(),
            format: target.format(),
            pipeline,
            vertices,
            count,
            uniform,
            binding,
            depth: depth(device, target.size()),
        }
    }
}

fn depth(device: &wgpu::Device, size: wgpu::Extent3d) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Mineral depth"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
}

fn pipeline(device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Mineral field"),
        source: wgpu::ShaderSource::Wgsl(include_str!("minerals.wgsl").into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Faceted minerals"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("project"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: 24,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x3],
            })],
            compilation_options: Default::default(),
        },
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("shade"),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}
