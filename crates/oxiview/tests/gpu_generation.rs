//! Public GPU operations across a process-wide device replacement.

#![cfg(feature = "gpu")]

use oxiview::{
    AppRunOptions, AppWindow, PixelSize, Size, WindowAttributes,
    gpu::{DeviceGeneration, GpuContext, GpuError, GpuRequirements, GpuTexture, wgpu},
    headless::{HeadlessPlatform, run_headless_multi_window_with_options},
};
use std::{sync::mpsc, time::Duration};

fn descriptor() -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("public GPU texture"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    }
}

fn written_texture(
    creator: &GpuContext,
    consumer: &GpuContext,
    desc: &wgpu::TextureDescriptor<'_>,
) -> Result<GpuTexture, GpuError> {
    let texture = creator.create_texture(desc)?;
    consumer.queue().write_texture(
        texture.texture().as_image_copy(),
        &[1, 2, 3, 255],
        Default::default(),
        desc.size,
    );
    consumer.validate_texture(&texture)?;
    assert_eq!(
        texture.size(),
        PixelSize {
            width: 1,
            height: 1
        }
    );
    assert_eq!(texture.format(), desc.format);
    let _view = texture.create_view_for(consumer, &Default::default())?;
    Ok(texture)
}

fn assert_retired(holder: &GpuContext, next: DeviceGeneration, desc: &wgpu::TextureDescriptor<'_>) {
    assert!(!holder.is_current());
    assert_eq!(holder.poll_generation_change(), Some(next));
    assert_eq!(holder.poll_generation_change(), None);
    assert!(matches!(
        holder.create_texture(desc),
        Err(GpuError::DeviceLost)
    ));
}

fn assert_stale<T>(result: Result<T, GpuError>, old: DeviceGeneration, active: DeviceGeneration) {
    assert!(
        matches!(result, Err(GpuError::StaleGeneration {texture_generation, current_generation})
        if texture_generation == old && current_generation == active)
    );
}

fn window_device() -> Result<GpuContext, Box<dyn std::error::Error>> {
    let (platform, _control) = HeadlessPlatform::new(Duration::from_millis(16))?;
    let (tx, rx) = mpsc::channel();
    let attributes = WindowAttributes {
        title: "GPU window context".into(),
        logical_size: Size::new(8.0, 8.0),
        resize_timeout: Duration::from_secs(1),
    };
    let window = AppWindow::view(attributes, move |context, _| {
        let _ = tx.send(context.gpu_context());
        oxiview::node()
    });
    let mut observed = None;
    run_headless_multi_window_with_options(
        platform,
        AppRunOptions::default().with_gpu_requirements(GpuRequirements::new()),
        vec![window],
        |main, _| {
            observed =
                Some(rx.recv_timeout(Duration::from_secs(5)).map_err(|error| {
                    oxiview::desktop::Error::OperationFailed(error.to_string())
                })?);
            main.request_exit()
        },
    )?;
    Ok(observed.ok_or("ready did not run")??)
}

#[test]
fn shared_device_replacement_notifies_holders_and_rejects_stale_textures()
-> Result<(), Box<dyn std::error::Error>> {
    // Reserve a supported optional capability so recreation must replay the request.
    let features = wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES;
    GpuContext::require(GpuRequirements::new().with_features(features))?;
    let original = window_device()?;
    let mut cloned = original.clone();
    let independent = GpuContext::acquire()?;
    assert_eq!(original.device(), independent.device());
    assert_eq!(original.queue(), cloned.queue());
    assert!(!original.adapter_info().name.is_empty());
    assert_eq!(original.generation().as_u64(), 1);
    assert!(original.features().contains(features));
    assert_eq!(original.poll_generation_change(), None);

    let desc = descriptor();
    let texture = written_texture(&original, &independent, &desc)?;
    let raw = original.device().create_texture(&desc);
    let adopted = original.adopt_texture(raw.clone())?;
    assert_eq!(adopted.generation(), texture.generation());
    let mut empty = desc.clone();
    empty.size.depth_or_array_layers = 0;
    assert!(matches!(
        original.create_texture(&empty),
        Err(GpuError::InvalidTextureSize(_))
    ));

    let (tx, rx) = mpsc::channel();
    let guard = independent.on_generation_change(move |generation| {
        let current = GpuContext::acquire().map(|held| held.generation());
        let _ = tx.send((generation, current));
    });
    let next = cloned.simulate_device_loss()?;
    assert_eq!(next.as_u64(), 2);
    let (notified, current) = rx.try_recv()?;
    assert_eq!((notified, current?), (next, next));
    for holder in [&original, &cloned, &independent] {
        assert_retired(holder, next, &desc);
    }
    assert!(matches!(
        original.adopt_texture(raw.clone()),
        Err(GpuError::DeviceLost)
    ));
    assert_eq!(cloned.refresh()?, next);
    assert!(matches!(
        cloned.adopt_texture(raw),
        Err(GpuError::Texture(_))
    ));
    assert!(cloned.features().contains(features));
    assert!(cloned.is_current());
    let fresh = cloned.create_texture(&desc)?;
    assert_eq!(fresh.generation(), next);
    independent.current()?.validate_texture(&fresh)?;
    assert_stale(
        cloned.validate_texture(&texture),
        original.generation(),
        next,
    );
    assert_stale(
        adopted.create_view_for(&original, &Default::default()),
        original.generation(),
        next,
    );
    drop(guard);
    cloned.simulate_device_loss()?;
    assert!(matches!(
        rx.try_recv(),
        Err(mpsc::TryRecvError::Disconnected)
    ));
    Ok(())
}
