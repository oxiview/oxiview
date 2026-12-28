//! Offscreen parity between the hero's WGSL fragment shader and CPU fallback.

use oxiview::{
    PixelSize,
    gpu::{GpuContext, wgpu},
    luminous::{
        AURORA_LIGHT_FIELD_WGSL, AuroraLightFieldSpec, LuminousAppearance, render_aurora_cpu,
    },
};
use std::{sync::mpsc, time::Duration};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

// Rows aligned to 256 bytes keep the GPU readback tightly packed in RGBA order.
const SIZE: PixelSize = PixelSize {
    width: 128,
    height: 56,
};
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const TIMEOUT: Duration = Duration::from_secs(30);

fn aurora_pipeline(device: &wgpu::Device) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Aurora parity shader"),
        source: wgpu::ShaderSource::Wgsl(AURORA_LIGHT_FIELD_WGSL.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Aurora parity pipeline"),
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
            targets: &[Some(FORMAT.into())],
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn render_gpu(
    ctx: &GpuContext,
    pipeline: &wgpu::RenderPipeline,
    spec: AuroraLightFieldSpec,
) -> TestResult<Vec<u8>> {
    let device = ctx.device();
    let size = wgpu::Extent3d {
        width: SIZE.width,
        height: SIZE.height,
        depth_or_array_layers: 1,
    };
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Aurora sRGB target"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let group = bind_uniforms(ctx, pipeline, spec);
    let view = target.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
    read_back(ctx, encoder, target)
}

fn bind_uniforms(
    ctx: &GpuContext,
    pipeline: &wgpu::RenderPipeline,
    spec: AuroraLightFieldSpec,
) -> wgpu::BindGroup {
    let device = ctx.device();
    let uniforms = [
        spec.time_secs as f32,
        spec.pointer.0 as f32,
        spec.pointer.1 as f32,
        spec.accent_hue_deg as f32,
        SIZE.width as f32,
        SIZE.height as f32,
        f32::from(spec.appearance == LuminousAppearance::PorcelainLight),
        0.0,
    ];
    let uniform = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Aurora parameters"),
        size: 32,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    ctx.queue()
        .write_buffer(&uniform, 0, uniforms.map(f32::to_le_bytes).as_flattened());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: uniform.as_entire_binding(),
        }],
    })
}

fn read_back(
    ctx: &GpuContext,
    mut encoder: wgpu::CommandEncoder,
    target: wgpu::Texture,
) -> TestResult<Vec<u8>> {
    let device = ctx.device();
    let size = target.size();
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Aurora readback"),
        size: u64::from(SIZE.width * 4 * SIZE.height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(SIZE.width * 4),
                rows_per_image: Some(SIZE.height),
            },
        },
        size,
    );
    let submission = ctx.queue().submit([encoder.finish()]);
    let (sender, receiver) = mpsc::sync_channel(1);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
    device.poll(wgpu::PollType::Wait {
        submission_index: Some(submission),
        timeout: Some(TIMEOUT),
    })?;
    receiver.recv_timeout(TIMEOUT)??;
    let pixels = buffer.slice(..).get_mapped_range()?.to_vec();
    buffer.unmap();
    Ok(pixels)
}

#[test]
fn aurora_animated_light_and_dark_srgb_pixels_match_the_cpu_fallback() -> TestResult {
    let ctx = GpuContext::acquire()?;
    let pipeline = aurora_pipeline(ctx.device());
    for appearance in [
        LuminousAppearance::ObsidianDark,
        LuminousAppearance::PorcelainLight,
    ] {
        for (time_secs, pointer, accent_hue_deg) in [
            (0.0, (0.5, 0.35), 238.0),
            (1.75, (0.91, 0.18), 175.0),
            (7.125, (0.73, 0.84), 320.0),
        ] {
            let spec = AuroraLightFieldSpec {
                time_secs,
                pointer,
                accent_hue_deg,
                appearance,
            };
            let cpu = render_aurora_cpu(spec, SIZE);
            let gpu = render_gpu(&ctx, &pipeline, spec)?;
            assert_eq!(gpu.len(), cpu.pixels().len());
            for (i, (&a, &b)) in gpu.iter().zip(cpu.pixels()).enumerate() {
                // GPU evaluation uses f32 and hardware sRGB encoding. Alpha is exactly opaque.
                let tolerance = if i % 4 == 3 { 0 } else { 2 };
                assert!(
                    a.abs_diff(b) <= tolerance,
                    "{spec:?} byte {i}: GPU {a}, CPU {b}"
                );
            }
        }
    }
    Ok(())
}
