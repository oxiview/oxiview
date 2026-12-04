//! Device loss is process-wide, so this integration binary owns its generation changes.
#![cfg(feature = "gpu")]

use oxiview_app::gpu::{GpuContext, GpuError, TextureTripleBuffer, wgpu};
use oxiview_base::{PixelSize, Rect, RgbaImage, TextureEncoding};
use oxiview_render_wgpu::RenderContext;
use oxiview_scene::{NodeKind, Primitive, Scene};

#[test]
fn obsolete_slots_fall_back_until_a_recreated_producer_publishes()
-> Result<(), Box<dyn std::error::Error>> {
    let ctx = GpuContext::acquire()?;
    let size = PixelSize {
        width: 1,
        height: 1,
    };
    let (mut producer, consumer) = TextureTripleBuffer::create(&ctx, size, TextureEncoding::Srgb)?;
    let mut scene = Scene::new();
    let external = consumer
        .latest()
        .1
        .with_fallback(RgbaImage::new(size, vec![0, 0, 255, 255])?);
    let root = scene.insert(
        None,
        0,
        NodeKind::Draw(Primitive::ExternalTexture(
            Rect::new(0.0, 0.0, 1.0, 1.0),
            external,
        )),
    )?;
    let render = RenderContext::new()?;
    let write = |ctx: &GpuContext, target: &oxiview_app::gpu::GpuTexture, rgba: [u8; 4]| {
        ctx.queue().write_texture(
            target.texture().as_image_copy(),
            &rgba,
            wgpu::TexelCopyBufferLayout::default(),
            target.texture().size(),
        );
    };
    write(&ctx, producer.back_texture(&ctx)?, [255, 0, 0, 255]);
    producer.publish(&ctx)?;
    assert_eq!(
        render.render(&scene, root, size)?.pixels(),
        &[255, 0, 0, 255]
    );
    write(&ctx, producer.back_texture(&ctx)?, [255, 255, 0, 255]);
    producer.publish(&ctx)?;
    let next = ctx.simulate_device_loss()?;
    assert_eq!(ctx.generation().as_u64() + 1, next.as_u64());
    let current = ctx.current()?;
    assert!(matches!(
        producer.back_texture(&ctx),
        Err(GpuError::DeviceLost | GpuError::StaleGeneration { .. })
    ));
    assert!(matches!(
        producer.publish(&ctx),
        Err(GpuError::DeviceLost | GpuError::StaleGeneration { .. })
    ));
    assert!(matches!(
        producer.back_texture(&current),
        Err(GpuError::StaleGeneration { .. })
    ));
    assert_eq!(
        render.render(&scene, root, size)?.pixels(),
        &[0, 0, 255, 255]
    );
    producer.recreate(&current)?;
    assert_eq!(
        render.render(&scene, root, size)?.pixels(),
        &[0, 0, 255, 255]
    );
    write(&current, producer.back_texture(&current)?, [0, 255, 0, 255]);
    producer.publish(&current)?;
    assert_eq!(
        render.render(&scene, root, size)?.pixels(),
        &[0, 255, 0, 255]
    );
    Ok(())
}
