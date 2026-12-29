//! Offscreen regressions for immutable images larger than an atlas page.

use super::*;
use crate::RenderContext;
use oxiview_base::{Affine, Rect};
use oxiview_scene::{NodeKind, Primitive, Scene};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn strip(pixel: [u8; 4]) -> TestResult<RgbaImage> {
    let size = PixelSize {
        width: u32::from(SIDE) + 1,
        height: 1,
    };
    Ok(RgbaImage::new(size, pixel.repeat(size.width as usize))?)
}

#[test]
fn scrolling_large_images_reuses_uploads_until_the_device_changes() -> TestResult {
    let size = PixelSize {
        width: 48,
        height: 16,
    };
    let first = strip([0, 255, 0, 255])?;
    let second = strip([255, 0, 0, 255])?;
    let context = RenderContext::new()?;
    let mut process = context.process.lock().map_err(|e| e.to_string())?;
    for _ in 0..2 {
        process.lose_device();
        process.ensure_device()?;
        let gpu = process.gpu.as_mut().ok_or("missing GPU")?;
        for offset in [0., 1., 2.5, 0.] {
            // Different scene generations share the same immutable backing images.
            let mut scene = Scene::new();
            let root = scene.insert(
                None,
                0,
                NodeKind::Transform(Affine::new([1., 0., 0., 1., offset, 0.])),
            )?;
            for (index, source) in [&first, &second, &first].into_iter().enumerate() {
                let x = index as f64 * 16.;
                scene.insert(
                    Some(root),
                    index,
                    NodeKind::Draw(Primitive::Image(
                        Rect::new(x, 0., x + 16., 16.),
                        source.clone(),
                    )),
                )?;
            }
            let output = gpu
                .render_scene(&scene.encode(root)?, size, None, true)?
                .ok_or("missing pixels")?;
            assert_eq!(&output.pixels()[32..36], &[0, 255, 0, 255]);
            assert_eq!(&output.pixels()[96..100], &[255, 0, 0, 255]);
            assert_eq!(&output.pixels()[160..164], &[0, 255, 0, 255]);
            let atlas = &gpu.vector.as_ref().ok_or("missing Vello")?.atlas;
            assert_eq!(atlas.counters.overflow_uploads, 2);
        }
    }
    Ok(())
}

#[test]
fn large_texture_budget_evicts_cold_images_and_preserves_pending_draws() -> TestResult {
    let context = RenderContext::new()?;
    let mut process = context.process.lock().map_err(|e| e.to_string())?;
    process.ensure_device()?;
    let gpu = process.gpu.as_ref().ok_or("missing GPU")?;
    let mut atlas = Atlas::new(&gpu.device);
    let a = strip([12, 9, 0, 255])?;
    let b = strip([7, 9, 0, 255])?;
    let c = strip([42, 9, 0, 255])?;
    let bytes = a.pixels().len();
    atlas.large = LargeImages::new(bytes * 2);
    let batch = |atlas: &mut Atlas, images: &[&RgbaImage]| -> TestResult<LargeImageCacheStats> {
        let mut frame = atlas.frame(
            images
                .iter()
                .map(|image| Source::Image(image).key())
                .collect(),
        );
        for &image in images {
            atlas.image(&gpu.device, &gpu.queue, &mut frame, Source::Image(image))?;
        }
        Ok(atlas.large_image_cache_stats())
    };

    let warm = batch(&mut atlas, &[&a, &b])?;
    assert_eq!(warm.uploads, 2);
    assert_eq!(warm.resident_bytes, bytes * 2);
    assert_eq!(warm.resident_images, 2);
    // C appears before A and B in paint order, with both of them pinned.
    let pinned = batch(&mut atlas, &[&c, &a, &b, &c])?;
    assert_eq!(pinned.uploads, 3);
    assert_eq!(pinned.evictions, 0);
    assert_eq!(pinned.hits, 2);
    assert_eq!(pinned.resident_bytes, bytes * 2);
    batch(&mut atlas, &[&a])?;
    let replaced = batch(&mut atlas, &[&c])?;
    assert_eq!(replaced.evictions, 1);
    assert_eq!(replaced.resident_images, 2);
    assert_eq!(replaced.resident_bytes, bytes * 2);
    let reused = batch(&mut atlas, &[&a, &c])?;
    assert_eq!(reused.uploads, replaced.uploads);
    assert_eq!(reused.hits, replaced.hits + 2);

    let too_large = RgbaImage::new(
        PixelSize {
            width: 1,
            height: a.width() * 3,
        },
        [101, 90, 0, 200].repeat(3 * a.width() as usize),
    )?;
    let bypass = batch(&mut atlas, &[&too_large, &too_large])?;
    assert_eq!(bypass.evictions, reused.evictions);
    assert_eq!(bypass.resident_bytes, reused.resident_bytes);
    assert_eq!(bypass.uploads, reused.uploads + 1);
    assert_eq!(
        batch(&mut atlas, &[&too_large])?.uploads,
        bypass.uploads + 1
    );
    Ok(())
}

#[test]
fn large_images_entry_ceiling_limits_thin_strips() -> TestResult {
    let context = RenderContext::new()?;
    let mut process = context.process.lock().map_err(|e| e.to_string())?;
    process.ensure_device()?;
    let gpu = process.gpu.as_ref().ok_or("missing GPU")?;
    let mut atlas = Atlas::new(&gpu.device);
    for _ in 0..=MAX_LARGE_IMAGES {
        let mut frame = atlas.frame(HashSet::new());
        let image = strip([6, 200, 10, 255])?;
        atlas.image(&gpu.device, &gpu.queue, &mut frame, Source::Image(&image))?;
    }
    let stats = atlas.large_image_cache_stats();
    assert_eq!(stats.uploads, MAX_LARGE_IMAGES as u64 + 1);
    assert_eq!(stats.evictions, 1);
    assert_eq!(stats.resident_images, MAX_LARGE_IMAGES);
    assert_eq!(
        stats.resident_bytes,
        MAX_LARGE_IMAGES * (usize::from(SIDE) + 1) * 4
    );
    Ok(())
}

#[test]
fn upload_bytes_match_linear_premultiplication_for_every_channel_and_alpha() -> TestResult {
    let mut rgba = Vec::new();
    let mut expected = Vec::new();
    for a in 0..=255u8 {
        for r in 0..=255u8 {
            let (g, b) = (255 - r, r ^ 0x55);
            rgba.extend([r, g, b, a]);
            let [r, g, b, a] = oxiview_base::Color::from_rgba8(r, g, b, a).to_linear();
            for channel in [r * a, g * a, b * a, a] {
                expected.extend(f16::from_f32(channel).to_le_bytes());
            }
        }
    }
    let raster = RgbaImage::new(
        PixelSize {
            width: 256,
            height: 256,
        },
        rgba,
    )?;
    assert_eq!(Source::Image(&raster).pixels(), expected);
    Ok(())
}

#[test]
fn opaque_standalone_sampling_matches_the_linear_half_float_path() -> TestResult {
    let size = PixelSize {
        width: 1028,
        height: 2,
    };
    let mut rgba = Vec::new();
    for y in 0..size.height {
        for x in 0..size.width {
            let v = x as u8;
            rgba.extend([v, 255 - v, if (x + y) % 2 == 0 { 255 } else { 0 }, 255]);
        }
    }
    let photo = RgbaImage::new(size, rgba.clone())?;
    // One translucent pixel outside the viewport selects the original linear
    // premultiplication path for all other texels in this reference image.
    *rgba.last_mut().ok_or("empty image")? = 254;
    let reference = RgbaImage::new(size, rgba)?;
    assert!(photo.is_opaque() && !reference.is_opaque());
    let source = Source::Image(&photo);
    let (format, bytes) = source.standalone();
    assert_eq!(format, wgpu::TextureFormat::Rgba8UnormSrgb);
    assert!(matches!(bytes,Cow::Borrowed(data) if data.as_ptr()==photo.pixels().as_ptr()));
    assert_eq!(
        Source::Image(&reference).standalone().0,
        wgpu::TextureFormat::Rgba16Float
    );

    let context = RenderContext::new()?;
    for width in [1028, 514] {
        let render = |image: &RgbaImage| -> TestResult<RgbaImage> {
            let mut scene = Scene::new();
            let root = scene.insert(
                None,
                0,
                NodeKind::Draw(Primitive::Image(
                    Rect::new(0., 0., f64::from(width), 2.),
                    image.clone(),
                )),
            )?;
            Ok(context.render(
                &scene,
                root,
                PixelSize {
                    width: width - 2,
                    height: 2,
                },
            )?)
        };
        let actual = render(&photo)?;
        let expected = render(&reference)?;
        // Hardware decoding and an explicit half-float LUT may round either
        // side of the same 8-bit boundary after linear-light interpolation.
        for (i, (&a, &b)) in actual.pixels().iter().zip(expected.pixels()).enumerate() {
            assert!(a.abs_diff(b) <= 1, "width {width} byte {i}: {a} vs {b}");
        }
        if width == 514 {
            assert!(actual.pixels()[2].abs_diff(188) <= 1);
        }
    }
    Ok(())
}

#[test]
fn pinned_page_overflow_reuses_four_thumbnails_across_frames() -> TestResult {
    let context = RenderContext::new()?;
    let mut process = context.process.lock().map_err(|e| e.to_string())?;
    process.ensure_device()?;
    let gpu = process.gpu.as_ref().ok_or("missing GPU")?;
    let mut atlas = Atlas::new(&gpu.device);
    let side = u32::from(SIDE);
    let page = RgbaImage::new(
        PixelSize {
            width: side,
            height: side - 24,
        },
        [23, 33, 72, 255].repeat((side * (side - 24)) as usize),
    )?;
    let mut frame = atlas.frame(HashSet::new());
    atlas.image(&gpu.device, &gpu.queue, &mut frame, Source::Image(&page))?;
    let mut thumbs = Vec::new();
    for i in 0..4 {
        thumbs.push(RgbaImage::new(
            PixelSize {
                width: 256,
                height: 88,
            },
            [i, 35, 81, if i == 0 { 127 } else { 255 }].repeat(256 * 88),
        )?);
    }
    let batch = |atlas: &mut Atlas, pinned: bool| -> TestResult<LargeImageCacheStats> {
        let mut required: HashSet<_> = thumbs
            .iter()
            .map(|image| Source::Image(image).key())
            .collect();
        if pinned {
            required.insert(Source::Image(&page).key());
        }
        let mut frame = atlas.frame(required);
        for thumb in &thumbs {
            atlas.image(&gpu.device, &gpu.queue, &mut frame, Source::Image(thumb))?;
        }
        Ok(atlas.large_image_cache_stats())
    };
    let warm = batch(&mut atlas, true)?;
    assert_eq!(warm.resident_bytes, 256 * 88 * (3 * 4 + 8));
    assert_eq!(warm.uploads, 4);
    let cold = RgbaImage::new(
        PixelSize {
            width: side,
            height: 24,
        },
        [17, 61, 144, 255].repeat((side * 24) as usize),
    )?;
    atlas.image(&gpu.device, &gpu.queue, &mut frame, Source::Image(&cold))?;
    let reused = batch(&mut atlas, true)?;
    assert!(atlas.entries.contains_key(&Source::Image(&cold).key()));
    assert_eq!(reused.hits, 4);
    assert_eq!(reused.uploads, warm.uploads);
    let promoted = batch(&mut atlas, false)?;
    assert_eq!(promoted.resident_bytes, 0);
    assert_eq!(promoted.resident_images, 0);
    assert!(
        thumbs
            .iter()
            .all(|t| atlas.entries.contains_key(&Source::Image(t).key()))
    );
    Ok(())
}

#[test]
fn cold_thumbnail_cannot_displace_an_entire_fragmented_page() -> TestResult {
    let context = RenderContext::new()?;
    let mut process = context.process.lock().map_err(|e| e.to_string())?;
    process.ensure_device()?;
    let gpu = process.gpu.as_ref().ok_or("missing GPU")?;
    let mut atlas = Atlas::new(&gpu.device);
    let mut old = atlas.frame(HashSet::new());
    let mut keys = Vec::new();
    // Fill the page with small retained images. A new half-page square cannot
    // be assembled by sacrificing a few of them, even if none are pinned.
    for i in 0..64u8 {
        let image = RgbaImage::new(
            PixelSize {
                width: 128,
                height: 128,
            },
            [i, 1, 2, 255].repeat(128 * 128),
        )?;
        keys.push(Source::Image(&image).key());
        atlas.image(&gpu.device, &gpu.queue, &mut old, Source::Image(&image))?;
    }
    assert_eq!(atlas.entries.len(), 64);
    let thumbnail = RgbaImage::new(
        PixelSize {
            width: 512,
            height: 512,
        },
        [4, 5, 6, 255].repeat(512 * 512),
    )?;
    let mut frame = atlas.frame(HashSet::from([keys[0]]));
    atlas.image(
        &gpu.device,
        &gpu.queue,
        &mut frame,
        Source::Image(&thumbnail),
    )?;
    assert!(atlas.entries.contains_key(&keys[0]));
    assert_eq!(atlas.counters.evictions, 8);
    assert_eq!(atlas.large.stats.uploads, 1);
    let mut next = atlas.frame(HashSet::from([keys[0]]));
    atlas.image(
        &gpu.device,
        &gpu.queue,
        &mut next,
        Source::Image(&thumbnail),
    )?;
    assert_eq!(atlas.counters.evictions, 8);
    assert_eq!(atlas.large.stats.hits, 1);
    Ok(())
}
