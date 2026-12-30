use super::*;
use crate::{RenderContext, RgbaImage, copy::SURFACE_FORMATS, straight};
use objc2::runtime::NSObject;
use objc2_foundation::NSSize;
use objc2_metal::{
    MTLCommandBufferStatus, MTLOrigin, MTLRegion, MTLSize, MTLStorageMode, MTLTextureDescriptor,
    MTLTextureUsage,
};
use objc2_quartz_core::CAMetalLayer;
use oxiview_base::{Color, CornerRadii, Rect};
use oxiview_scene::{Brush, NodeKind, Primitive, Scene};

#[test]
fn native_resource_validation_checks_type_extent_format_and_device()
-> Result<(), Box<dyn std::error::Error>> {
    objc2::rc::autoreleasepool(|_| {
        let context = RenderContext::new()?;
        let process = context.process.lock().map_err(|e| e.to_string())?;
        let gpu = process.gpu.as_ref().ok_or("missing Metal device")?;
        // SAFETY: Keep the native device and queue alive with their HAL guards.
        let device = unsafe { gpu.device.as_hal::<wgpu::hal::api::Metal>() }
            .ok_or("missing Metal device HAL")?;
        // SAFETY: Access the queue only for this test while the process is locked.
        let queue = unsafe { gpu.queue.as_hal::<wgpu::hal::api::Metal>() }
            .ok_or("missing Metal queue HAL")?;
        let size = PixelSize {
            width: 16,
            height: 17,
        };
        let format = wgpu::TextureFormat::Bgra8Unorm;
        let layer = CAMetalLayer::new();
        layer.setDevice(Some(device.raw_device()));
        layer.setPixelFormat(native_format(format)?);
        layer.setDrawableSize(NSSize::new(f64::from(size.width), f64::from(size.height)));
        let first = layer
            .nextDrawable()
            .ok_or("missing first detached drawable")?;
        let second = layer
            .nextDrawable()
            .ok_or("missing second detached drawable")?;
        let drawable = drawable_resource(&first).ok_or("native drawable downcast failed")?;
        assert!(ptr::eq(&**drawable, &*first));
        let native_fake = Retained::as_ptr(&first).addr();
        assert!(drawable_resource(&native_fake).is_none());
        assert!(drawable_resource(&*first).is_none());
        assert!(drawable_resource(&NSObject::new()).is_none());

        let target = Target::new(drawable, &gpu.device, size, format)?;
        assert!(target.is_some());
        assert!(
            Target::new(
                drawable,
                &gpu.device,
                PixelSize { width: 17, ..size },
                format
            )?
            .is_none()
        );
        assert!(
            Target::new(
                drawable,
                &gpu.device,
                size,
                wgpu::TextureFormat::Bgra8UnormSrgb
            )?
            .is_none()
        );
        // A separate NSObject supplies a distinct native object identity
        // even on a machine with a single Metal device.
        let other = NSObject::new();
        assert!(Target::for_device(drawable, other.as_ref(), size, format)?.is_none());
        let command = queue
            .as_raw()
            .commandBuffer()
            .ok_or("missing command buffer")?;
        drop(queue);
        drop(device);

        let presentation = MetalPresentation::new(process, command.clone(), drawable, None);
        assert!(!presentation.present(&second, false));
        assert_eq!(command.status(), MTLCommandBufferStatus::NotEnqueued);

        let process = context.process.lock().map_err(|e| e.to_string())?;
        let presentation = MetalPresentation::new(process, command.clone(), drawable, None);
        assert!(presentation.present(&first, false));
        assert_ne!(command.status(), MTLCommandBufferStatus::NotEnqueued);
        Ok(())
    })
}

#[test]
fn metal_output_draws_current_scene_into_distinct_textures()
-> Result<(), Box<dyn std::error::Error>> {
    let size = PixelSize {
        width: 17,
        height: 19,
    };
    let context = RenderContext::new()?;
    let mut process = context.process.lock().map_err(|e| e.to_string())?;
    let gpu = process.gpu.as_mut().ok_or("missing Metal device")?;
    let mut scene = Scene::new();
    let first = scene.insert(
        None,
        0,
        NodeKind::Draw(Primitive::Fill(
            Rect::new(1.0, 2.0, 9.0, 10.0),
            CornerRadii::uniform(2.0),
            Brush::Solid(Color::from_rgba8(85, 46, 218, 204)),
        )),
    )?;
    let second = scene.insert(
        None,
        0,
        NodeKind::Draw(Primitive::Image(
            Rect::new(8.0, 7.0, 16.0, 18.0),
            RgbaImage::new(
                PixelSize {
                    width: 1,
                    height: 1,
                },
                vec![14, 207, 95, 153],
            )?,
        )),
    )?;
    // Exercise both sides of the opaque sRGB conversion shortcut on the
    // same linear attachment, including dark colors near the transfer knee.
    for (i, alpha) in [255, 254].into_iter().enumerate() {
        let x = (i * 4) as f64;
        scene.insert(
            Some(second),
            i,
            NodeKind::Draw(Primitive::Fill(
                Rect::new(x, 0., x + 4., 5.),
                CornerRadii::default(),
                Brush::Solid(Color::from_rgba8(10, 11, 203, alpha)),
            )),
        )?;
    }
    let first = scene.encode(first)?;
    let second = scene.encode(second)?;
    assert!(!crate::vector::needs_vello(&first));
    assert!(crate::vector::needs_vello(&second));
    for format in SURFACE_FORMATS {
        gpu.metal_blitter.warm_up(&gpu.device, format)?;
        let mut targets = test_textures(gpu, size, format)?;

        // Queue the scenes without a CPU-side GPU wait between them.
        for (encoded, target) in [&first, &second].into_iter().zip(&mut targets) {
            gpu.render_metal(
                encoded,
                size,
                target,
                &FrameChecks {
                    can_submit: &|| true,
                    observer: None,
                },
            )?;
            target
                .command
                .as_ref()
                .ok_or("missing test render command")?
                .commit();
        }
        for (encoded, target) in [&first, &second].into_iter().zip(&targets) {
            assert_texture_parity(gpu, encoded, target, size, format)?;
        }
    }
    Ok(())
}

fn test_textures(
    gpu: &crate::device::Gpu,
    size: PixelSize,
    format: wgpu::TextureFormat,
) -> Result<[Target; 2], Box<dyn std::error::Error>> {
    // SAFETY: Obtain and retain the matching native wgpu device.
    let device = unsafe { gpu.device.as_hal::<wgpu::hal::api::Metal>() }
        .ok_or("missing Metal HAL")?
        .raw_device()
        .clone();
    // SAFETY: The small nonzero extent and format are valid Metal arguments.
    let desc = unsafe {
        MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            native_format(format)?,
            size.width as usize,
            size.height as usize,
            false,
        )
    };
    desc.setStorageMode(MTLStorageMode::Shared);
    desc.setUsage(MTLTextureUsage::RenderTarget);
    let a = device
        .newTextureWithDescriptor(&desc)
        .ok_or("first Metal test texture")?;
    let b = device
        .newTextureWithDescriptor(&desc)
        .ok_or("second Metal test texture")?;
    assert_ne!(Retained::as_ptr(&a), Retained::as_ptr(&b));
    Ok([a, b].map(|texture| Target {
        texture,
        format,
        command: None,
    }))
}

fn assert_texture_parity(
    gpu: &mut crate::device::Gpu,
    encoded: &oxiview_scene::EncodedScene,
    target: &Target,
    size: PixelSize,
    format: wgpu::TextureFormat,
) -> Result<(), Box<dyn std::error::Error>> {
    let command = target.command.as_ref().ok_or("missing submitted command")?;
    command.waitUntilCompleted();
    assert_eq!(command.status(), MTLCommandBufferStatus::Completed);
    let reference = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Metal output parity reference"),
        size: wgpu::Extent3d {
            width: size.width,
            height: size.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let expected = gpu
        .render_scene(encoded, size, Some(&reference), true)?
        .ok_or("missing reference pixels")?;
    let mut raw = vec![0u8; size.width as usize * size.height as usize * 4];
    // SAFETY: The completed command wrote every pixel. The shared
    // RGBA/BGRA8 texture and full region exactly fit this buffer.
    unsafe {
        target.texture.getBytes_bytesPerRow_fromRegion_mipmapLevel(
            NonNull::new(raw.as_mut_ptr().cast()).ok_or("missing pixel buffer")?,
            size.width as usize * 4,
            MTLRegion {
                origin: MTLOrigin { x: 0, y: 0, z: 0 },
                size: MTLSize {
                    width: size.width as usize,
                    height: size.height as usize,
                    depth: 1,
                },
            },
            0,
        );
    }
    for p in raw.as_chunks_mut::<4>().0 {
        if matches!(
            format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        ) {
            p.swap(0, 2);
        }
        let alpha = p[3];
        for channel in &mut p[..3] {
            *channel = straight(*channel, alpha);
        }
    }
    assert_eq!(
        raw,
        expected.pixels(),
        "Metal output differs for {format:?}"
    );
    Ok(())
}
