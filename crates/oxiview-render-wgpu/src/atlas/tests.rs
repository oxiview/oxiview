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
    let bytes = a.pixels().len() * 2;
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
        MAX_LARGE_IMAGES * (usize::from(SIDE) + 1) * 8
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
