//! Shared-device WGSL OKLCH Aurora light field with seamless CPU fallback.

use oxiview::gpu::{
    DeviceGeneration, GpuContext, GpuError, TextureConsumer, TextureProducer, TextureTripleBuffer,
    mount_texture_consumer, wgpu,
};
use oxiview::luminous::{
    AURORA_LIGHT_FIELD_WGSL, AuroraLightFieldSpec, LuminousAppearance, render_aurora_cpu,
};
use oxiview::{ExternalTexture, ExternalTextureId, PixelSize, TextureEncoding, UiError, View};
use oxiview_core::ExternalTextureSource;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const GPU_SURFACE_SIZE: PixelSize = PixelSize {
    width: 640,
    height: 280,
};
const CPU_MAX_WIDTH: u32 = 240;
const CPU_MAX_HEIGHT: u32 = 120;

/// Manages either a triple-buffered `wgpu` Aurora shader pass or a cached CPU fallback.
pub(crate) struct AuroraSurface {
    spec: Rc<Cell<AuroraLightFieldSpec>>,
    gpu_enabled: bool,
    gpu: Option<GpuAurora>,
    last_drawn: Option<AuroraLightFieldSpec>,
}

struct GpuAurora {
    ctx: GpuContext,
    generation: DeviceGeneration,
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    producer: TextureProducer,
    consumer: TextureConsumer,
}

impl AuroraSurface {
    /// Creates an Aurora surface controller; GPU initialization is deferred until `gpu_enabled`.
    pub(crate) fn new(spec: Rc<Cell<AuroraLightFieldSpec>>, gpu_enabled: bool) -> Self {
        let mut surface = Self {
            spec,
            gpu_enabled,
            gpu: None,
            last_drawn: None,
        };
        if gpu_enabled {
            let _ = surface.ensure_gpu();
            let _ = surface.render_if_needed();
        }
        surface
    }

    /// Binds either the triple-buffered GPU consumer or a cached CPU rasterizer onto `view`.
    pub(crate) fn mount_on(&self, view: View) -> View {
        if let Some(gpu) = &self.gpu {
            let fallback = render_aurora_cpu(
                self.spec.get(),
                PixelSize {
                    width: CPU_MAX_WIDTH,
                    height: CPU_MAX_HEIGHT,
                },
            );
            return mount_texture_consumer(view, gpu.consumer.clone(), Some(fallback));
        }
        view.bind_external_texture(CpuAuroraSource {
            spec: Rc::clone(&self.spec),
            last_key: None,
            texture: ExternalTexture::new(ExternalTextureId::allocate(), TextureEncoding::Srgb),
        })
    }

    /// Re-renders the WGSL light field into the back triple-buffer slot when `spec` changes.
    pub(crate) fn render_if_needed(&mut self) -> Result<(), GpuError> {
        if !self.gpu_enabled {
            return Ok(());
        }
        let current = self.spec.get();
        if self.last_drawn == Some(current) && self.gpu.as_ref().is_some_and(|g| g.ctx.is_current())
        {
            return Ok(());
        }
        if self.ensure_gpu()?.is_none() {
            return Ok(());
        }
        if let Some(gpu) = self.gpu.as_mut() {
            match gpu.draw(current) {
                Ok(()) => {
                    self.last_drawn = Some(current);
                }
                Err(GpuError::DeviceLost | GpuError::StaleGeneration { .. }) => {
                    self.gpu = None;
                    if let Some(rebuilt) = self.ensure_gpu()? {
                        rebuilt.draw(current)?;
                        self.last_drawn = Some(current);
                    }
                }
                Err(err) => return Err(err),
            }
        }
        Ok(())
    }

    fn ensure_gpu(&mut self) -> Result<Option<&mut GpuAurora>, GpuError> {
        let stale = self
            .gpu
            .as_ref()
            .is_some_and(|g| !g.ctx.is_current() || g.generation != g.ctx.generation());
        if stale {
            self.gpu = None;
        }
        if self.gpu.is_none() {
            let ctx = match GpuContext::acquire() {
                Ok(ctx) => ctx,
                Err(GpuError::NoAdapter(_)) => return Ok(None),
                Err(err) => return Err(err),
            };
            self.gpu = Some(GpuAurora::new(ctx)?);
        }
        Ok(self.gpu.as_mut())
    }
}

impl GpuAurora {
    fn new(ctx: GpuContext) -> Result<Self, GpuError> {
        let (producer, consumer) =
            TextureTripleBuffer::create(&ctx, GPU_SURFACE_SIZE, TextureEncoding::Srgb)?;
        let format = producer.back_texture(&ctx)?.texture().format();
        let device = ctx.device();
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Luminous Aurora Light Field"),
            source: wgpu::ShaderSource::Wgsl(AURORA_LIGHT_FIELD_WGSL.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Luminous Aurora Pipeline"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            primitive: Default::default(),
            depth_stencil: None,
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Aurora Uniforms"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Aurora Bind Group"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Ok(Self {
            generation: ctx.generation(),
            ctx,
            format,
            pipeline,
            uniform,
            bind_group,
            producer,
            consumer,
        })
    }

    fn draw(&mut self, spec: AuroraLightFieldSpec) -> Result<(), GpuError> {
        let target = self.producer.back_texture(&self.ctx)?.texture();
        let size = target.size();
        let is_light = if spec.appearance == LuminousAppearance::PorcelainLight {
            1.0f32
        } else {
            0.0f32
        };
        let uniforms: [f32; 8] = [
            spec.time_secs as f32,
            spec.pointer.0 as f32,
            spec.pointer.1 as f32,
            spec.accent_hue_deg as f32,
            size.width as f32,
            size.height as f32,
            is_light,
            0.0,
        ];
        self.ctx.queue().write_buffer(
            &self.uniform,
            0,
            uniforms.map(f32::to_le_bytes).as_flattened(),
        );
        let view = target.create_view(&Default::default());
        let mut encoder = self
            .ctx
            .device()
            .create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Aurora Light Field Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            let _ = self.format;
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.ctx.queue().submit([encoder.finish()]);
        self.producer.publish(&self.ctx)
    }
}

struct CpuAuroraSource {
    spec: Rc<Cell<AuroraLightFieldSpec>>,
    last_key: Option<(u64, u32, u32, u32, bool, PixelSize)>,
    texture: ExternalTexture,
}

impl ExternalTextureSource for CpuAuroraSource {
    fn prepare(
        &mut self,
        size: PixelSize,
        _: Option<oxiview::window::FrameTiming>,
    ) -> Result<ExternalTexture, UiError> {
        let spec = self.spec.get();
        let raster_size = PixelSize {
            width: size.width.clamp(1, CPU_MAX_WIDTH),
            height: size.height.clamp(1, CPU_MAX_HEIGHT),
        };
        let key = (
            (spec.time_secs * 20.0).round() as u64,
            (spec.pointer.0 * 100.0).round() as u32,
            (spec.pointer.1 * 100.0).round() as u32,
            spec.accent_hue_deg.round() as u32,
            spec.appearance == LuminousAppearance::PorcelainLight,
            raster_size,
        );
        if self.last_key != Some(key) {
            self.texture.fallback = Some(render_aurora_cpu(spec, raster_size));
            self.last_key = Some(key);
        }
        Ok(self.texture.clone())
    }
}

/// Shared handle allowing views to mount the Aurora light field.
pub(crate) type SharedAurora = Rc<RefCell<AuroraSurface>>;
