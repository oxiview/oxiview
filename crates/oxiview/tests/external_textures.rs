//! Applications can describe external content on the facade with and without GPU access.

use oxiview::{ExternalTexture, ExternalTextureId, Rect, TextureEncoding, node, window};

#[test]
fn external_content_mounts_through_the_default_facade() {
    let id = ExternalTextureId::allocate();
    assert_eq!(ExternalTextureId::from_raw(id.as_u64()), Some(id));
    let texture: window::ExternalTexture = ExternalTexture::new(id, TextureEncoding::default());
    let _view = node().external_texture(Rect::new(1.0, 2.0, 8.0, 9.0), texture);
}

#[cfg(feature = "gpu")]
#[test]
fn both_gpu_mounts_are_available_through_the_facade() -> Result<(), oxiview::gpu::GpuError> {
    use oxiview::gpu::{FrameTexture, GpuContext, TextureTripleBuffer, mount_texture_consumer};
    let ctx = GpuContext::acquire()?;
    let (_, consumer) = TextureTripleBuffer::create(
        &ctx,
        oxiview::PixelSize {
            width: 2,
            height: 2,
        },
        TextureEncoding::Linear,
    )?;
    let _stream = mount_texture_consumer(node(), consumer, None);
    let _callback = FrameTexture::new(TextureEncoding::Srgb, |_, _, _| Ok(())).mount(node());
    Ok(())
}

#[cfg(feature = "gpu")]
#[test]
fn sampling_views_require_compatible_formats_and_declared_alternates()
-> Result<(), oxiview::gpu::GpuError> {
    use oxiview::gpu::{GpuContext, GpuError, wgpu};
    use wgpu::TextureFormat::{Rgba8Unorm, Rgba8UnormSrgb, Rgba16Float};
    let ctx = GpuContext::acquire()?;
    let make = |format, view_formats| {
        ctx.create_texture(&wgpu::TextureDescriptor {
            label: Some("external sampling format"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats,
        })
    };
    let hdr = make(Rgba16Float, &[])?;
    assert!(matches!(
        hdr.sampling_view(&ctx, TextureEncoding::Srgb),
        Err(GpuError::Texture(_))
    ));
    let unorm = make(Rgba8Unorm, &[])?;
    assert!(matches!(
        unorm.sampling_view(&ctx, TextureEncoding::Srgb),
        Err(GpuError::Texture(_))
    ));
    let alternate = make(Rgba8Unorm, &[Rgba8UnormSrgb])?;
    let _decoded = alternate.sampling_view(&ctx, TextureEncoding::Srgb)?;
    let _linear = alternate.sampling_view(&ctx, TextureEncoding::Linear)?;
    Ok(())
}
