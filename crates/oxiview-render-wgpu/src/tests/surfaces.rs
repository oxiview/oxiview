//! Isolation and device-pixel phase regressions for scrolled filter panels.

use super::*;
use oxiview_scene::LayerId;

fn translation(x: f64, y: f64) -> NodeKind {
    NodeKind::Transform(Affine::new([1., 0., 0., 1., x, y]))
}

#[test]
fn clipped_surface_reuses_only_the_matching_raster_phase() -> TestResult {
    let context = RenderContext::new()?;
    let mut process = context.process.lock().map_err(|e| e.to_string())?;
    process.ensure_device()?;
    let gpu = process.gpu.as_mut().ok_or("no GPU")?;
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Transform(Affine::IDENTITY))?;
    scene.insert(Some(root), 0, fill(Rect::new(0., 0., 65., 64.), blue()))?;
    let viewport = scene.insert(
        Some(root),
        1,
        NodeKind::Clip(Clip::RoundedRect(
            Rect::new(5., 8., 58., 55.),
            CornerRadii::uniform(6.),
        )),
    )?;
    let placement = scene.insert(Some(viewport), 0, translation(8., 14.25))?;
    let surface = scene.insert(
        Some(placement),
        0,
        NodeKind::SurfaceLayer {
            id: LayerId::allocate(),
            rect: Rect::new(0., 0., 48., 34.),
        },
    )?;
    let bg = scene.insert(Some(surface), 0, fill(Rect::new(0., 0., 48., 34.), red()))?;
    scene.insert(Some(surface), 1, fill(Rect::new(0., 0., 24., 34.), blue()))?;
    scene.insert(
        Some(surface),
        2,
        NodeKind::Draw(Primitive::BackdropBlur {
            rect: Rect::new(11., 6., 36., 28.),
            radii: CornerRadii::uniform(3.),
            sigma: 1.5,
        }),
    )?;
    let render = |gpu: &mut crate::device::Gpu, scene: &Scene| -> Result<RgbaImage, Error> {
        let encoded = gpu.encode_scene(scene, root)?;
        gpu.render_scene(&encoded, SIZE, None, true)?
            .ok_or_else(|| Error::Surface("no image".into()))
    };
    let first = render(gpu, &scene)?;
    let before = gpu.layer_cache.stats;
    scene.replace(placement, translation(8., 6.25))?;
    let moved = render(gpu, &scene)?;
    assert_eq!(gpu.layer_cache.stats.hits, before.hits + 1);
    for y in 12..35 {
        for x in 10..50 {
            assert_eq!(pixel(&first, x, y + 8), pixel(&moved, x, y));
        }
    }
    assert_eq!(pixel(&moved, 40, 7), [0, 0, 255, 255]);
    scene.replace(placement, translation(8., 6.75))?;
    let other = render(gpu, &scene)?;
    assert_ne!(other, moved);
    assert_eq!(gpu.layer_cache.stats.misses, before.misses + 1);
    scene.replace(placement, translation(8., 6.25))?;
    assert_eq!(render(gpu, &scene)?, moved);
    assert_eq!(gpu.layer_cache.stats.hits, before.hits + 2);
    scene.replace(
        bg,
        fill(
            Rect::new(0., 0., 48., 34.),
            Color::from_rgba8(0, 255, 0, 255),
        ),
    )?;
    let updated = render(gpu, &scene)?;
    assert_ne!(updated, moved);
    assert_eq!(gpu.layer_cache.stats.misses, before.misses + 2);
    gpu.layer_cache.enabled = false;
    let direct = render(gpu, &scene);
    gpu.layer_cache.enabled = true;
    let direct = direct?;
    let max = updated
        .pixels()
        .iter()
        .zip(direct.pixels())
        .map(|(a, b)| a.abs_diff(*b))
        .max();
    assert!(max.is_some_and(|v| v <= 1), "largest difference {max:?}");
    Ok(())
}

#[test]
fn bounded_surface_caps_phases_and_rejects_an_old_scale() -> TestResult {
    let context = RenderContext::new()?;
    let mut process = context.process.lock().map_err(|e| e.to_string())?;
    process.ensure_device()?;
    let gpu = process.gpu.as_mut().ok_or("no GPU")?;
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, translation(3., 5.))?;
    let surface = scene.insert(
        Some(root),
        0,
        NodeKind::SurfaceLayer {
            id: LayerId::allocate(),
            rect: Rect::new(0., 0., 10., 10.),
        },
    )?;
    scene.insert(Some(surface), 0, fill(Rect::new(0., 0., 10., 10.), red()))?;
    let mut run = |scene: &Scene| -> Result<_, Error> {
        let encoded = gpu.encode_scene(scene, root)?;
        gpu.render_scene(&encoded, SIZE, None, true)?;
        Ok(gpu.layer_cache.stats)
    };
    let first = run(&scene)?;
    for step in 1_u32..9 {
        scene.replace(root, translation(3., 5. + f64::from(step) / 16.))?;
        let stats = run(&scene)?;
        assert!(stats.resident_layers <= first.resident_layers + 3);
        assert_eq!(stats.misses, first.misses + u64::from(step));
    }
    let warm = run(&scene)?;
    assert_eq!(warm.hits, first.hits + 1);
    scene.replace(
        root,
        NodeKind::Transform(Affine::new([2., 0., 0., 2., 3., 5.5])),
    )?;
    assert_eq!(run(&scene)?.misses, warm.misses + 1);
    Ok(())
}

#[test]
fn fractional_single_image_keeps_painter_order_and_exact_coverage() -> TestResult {
    let context = RenderContext::new()?;
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, translation(0.25, 0.5))?;
    scene.insert(Some(root), 0, fill(Rect::new(0., 0., 64., 64.), blue()))?;
    scene.insert(
        Some(root),
        1,
        NodeKind::Draw(Primitive::BackdropBlur {
            rect: Rect::new(1., 1., 3., 3.),
            radii: CornerRadii::default(),
            sigma: 1.,
        }),
    )?;
    let clip = scene.insert(
        Some(root),
        2,
        NodeKind::Clip(Clip::RoundedRect(
            Rect::new(6., 6., 52., 52.),
            CornerRadii::uniform(6.),
        )),
    )?;
    let layer = scene.insert(Some(clip), 0, NodeKind::Layer(LayerId::allocate()))?;
    let rect = Rect::new(0., 0., 60., 60.);
    let transparent = fill(rect, Color::from_rgba8(0, 0, 0, 0));
    scene.insert(Some(layer), 0, transparent.clone())?;
    let image = RgbaImage::new(
        PixelSize {
            width: 1,
            height: 1,
        },
        vec![255, 0, 0, 175],
    )?;
    scene.insert(
        Some(layer),
        1,
        NodeKind::Draw(Primitive::Image(rect, image)),
    )?;
    scene.insert(Some(layer), 2, transparent)?;
    scene.insert(Some(root), 3, fill(Rect::new(10., 10., 13., 13.), red()))?;
    let direct = context.render(&scene, root, SIZE)?;
    scene.replace(layer, NodeKind::Opacity(1.))?;
    let isolated = context.render(&scene, root, SIZE)?;
    let max = direct
        .pixels()
        .iter()
        .zip(isolated.pixels())
        .map(|(a, b)| a.abs_diff(*b))
        .max();
    assert!(max.is_some_and(|v| v <= 1), "largest difference {max:?}");
    assert_eq!(pixel(&direct, 11, 11), [255, 0, 0, 255]);
    Ok(())
}

#[test]
fn surface_filter_reads_past_its_rect_before_clipping_during_scroll() -> TestResult {
    let context = RenderContext::new()?;
    let mut process = context.process.lock().map_err(|e| e.to_string())?;
    process.ensure_device()?;
    let gpu = process.gpu.as_mut().ok_or("missing GPU")?;
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, translation(10., 10.))?;
    let rect = Rect::new(0., 0., 30., 30.);
    let surface = scene.insert(
        Some(root),
        0,
        NodeKind::SurfaceLayer {
            id: LayerId::allocate(),
            rect,
        },
    )?;
    scene.insert(Some(surface), 0, fill(Rect::new(-8., 0., 0., 30.), blue()))?;
    scene.insert(Some(surface), 1, fill(rect, red()))?;
    scene.insert(
        Some(surface),
        2,
        NodeKind::Draw(Primitive::BackdropBlur {
            rect,
            radii: CornerRadii::default(),
            sigma: 2.,
        }),
    )?;
    let render = |gpu: &mut crate::device::Gpu, scene: &Scene| -> Result<RgbaImage, Error> {
        let encoded = gpu.encode_scene(scene, root)?;
        gpu.render_scene(&encoded, SIZE, None, true)?
            .ok_or_else(|| Error::Surface("missing pixels".into()))
    };
    let full = render(gpu, &scene)?;
    assert!(
        pixel(&full, 10, 20)[2] > 90,
        "the blue pixels must contribute across the edge"
    );
    assert_eq!(pixel(&full, 9, 20), [0; 4]);
    scene.replace(root, translation(0., -4.))?;
    let clipped = render(gpu, &scene)?;
    assert_eq!(pixel(&clipped, 0, 6), pixel(&full, 10, 20));
    gpu.layer_cache.enabled = false;
    let direct = render(gpu, &scene);
    gpu.layer_cache.enabled = true;
    assert_eq!(clipped, direct?);
    Ok(())
}
