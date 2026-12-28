//! Window-free pixel and residency checks on the shared device with caching toggled per frame.

use oxiview_base::{
    Affine, Color, CornerRadii, Glyph, GlyphFont, GlyphKind, LayerId, PixelSize, Point, Rect,
    RgbaImage,
};
use oxiview_render_cpu::{CpuRenderer, Renderer};
use oxiview_render_wgpu::{LayerCacheStats, RenderContext};
use oxiview_scene::{BlendMode, Brush, Clip, NodeId, NodeKind, Primitive, Scene};
use std::sync::{Arc, Mutex, MutexGuard};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const SIZE: PixelSize = PixelSize {
    width: 120,
    height: 90,
};
static DEVICE: Mutex<()> = Mutex::new(());

fn setup() -> Result<(MutexGuard<'static, ()>, RenderContext)> {
    let guard = DEVICE.lock().unwrap_or_else(|e| e.into_inner());
    let ctx = RenderContext::new()?;
    ctx.set_layer_cache_budget(0)?;
    ctx.set_layer_cache_budget(64 << 20)?;
    ctx.set_layer_cache_enabled(true)?;
    Ok((guard, ctx))
}

fn color(value: u8) -> Color {
    Color::from_rgba8(value, value, value, 255)
}
fn fill(rect: Rect, value: u8) -> NodeKind {
    NodeKind::Draw(Primitive::Fill(
        rect,
        CornerRadii::default(),
        Brush::Solid(color(value)),
    ))
}

fn scene() -> Result<(Scene, NodeId)> {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, fill(Rect::new(0., 0., 120., 90.), 200))?;
    Ok((scene, root))
}
fn add(scene: &mut Scene, parent: NodeId, kind: NodeKind) -> Result<NodeId> {
    Ok(scene.insert(Some(parent), scene.children(Some(parent))?.len(), kind)?)
}
fn layer(scene: &mut Scene, parent: NodeId) -> Result<NodeId> {
    add(scene, parent, NodeKind::Layer(LayerId::allocate()))
}

fn glyph(x: f64, y: f64) -> NodeKind {
    NodeKind::Draw(Primitive::Glyph(Glyph {
        font: GlyphFont::new(Arc::from(
            &include_bytes!("../../oxiview-text/tests/fonts/OxiviewColorFixture.ttf")[..],
        )),
        glyph_id: 2,
        face_index: 0,
        size: 15.,
        origin: Point::new(x, y),
        color: color(110),
        variations: Arc::default(),
        kind: GlyphKind::Outline,
    }))
}

fn close(left: &RgbaImage, right: &RgbaImage, tolerance: u8) {
    let (i, diff) = left
        .pixels()
        .iter()
        .zip(right.pixels())
        .map(|(a, b)| a.abs_diff(*b))
        .enumerate()
        .max_by_key(|(_, diff)| *diff)
        .unwrap_or_default();
    assert!(
        diff <= tolerance,
        "at ({}, {}) channel {}: {} vs {}, tolerance {tolerance}",
        i / 4 % SIZE.width as usize,
        i / 4 / SIZE.width as usize,
        i % 4,
        left.pixels()[i],
        right.pixels()[i]
    );
}

fn compare(
    ctx: &RenderContext,
    scene: &Scene,
    root: NodeId,
    tolerance: u8,
) -> Result<(LayerCacheStats, RgbaImage)> {
    let cached = ctx.render(scene, root, SIZE)?;
    let stats = ctx.layer_cache_stats()?;
    ctx.set_layer_cache_enabled(false)?;
    let direct = ctx.render(scene, root, SIZE)?;
    ctx.set_layer_cache_enabled(true)?;
    close(&cached, &direct, tolerance);
    close(&cached, &CpuRenderer.render(scene, root, SIZE)?, 3);
    Ok((stats, cached))
}

fn placement(scale: f64, x: f64, y: f64) -> NodeKind {
    NodeKind::Composite {
        transform: Affine::new([scale, 0., 0., scale, x * scale, y * scale]),
        opacity: 1.,
        blend_mode: BlendMode::Normal,
    }
}

#[test]
fn sibling_edits_rasterize_only_changed_panels() -> Result {
    let (_guard, ctx) = setup()?;
    let (mut scene, root) = scene()?;
    let mut panels = Vec::new();
    for i in 0..3 {
        let x = f64::from(i) * 32.;
        let panel = layer(&mut scene, root)?;
        let rect = Rect::new(x, 0., x + 29., 32.);
        panels.push((add(&mut scene, panel, fill(rect, 60))?, rect));
        add(&mut scene, panel, glyph(x + 4., 20.))?;
    }
    let moving_parent = add(&mut scene, root, placement(1., 0.5, 40.))?;
    let moving = layer(&mut scene, moving_parent)?;
    let rect = Rect::new(2., 0., 30., 16.);
    let draw = add(&mut scene, moving, fill(rect, 80))?;
    let initial = ctx.layer_cache_stats()?;
    let (first, _) = compare(&ctx, &scene, root, 1)?;
    assert_eq!(first.misses - initial.misses, 3);
    scene.replace(draw, fill(rect, 100))?;
    let (second, image) = compare(&ctx, &scene, root, 1)?;
    assert_eq!(second.hits - first.hits, 3);
    assert_eq!(second.resident_layers, 3);
    scene.replace(panels[1].0, fill(panels[1].1, 150))?;
    let (last, updated) = compare(&ctx, &scene, root, 1)?;
    assert_eq!(
        (last.hits - second.hits, last.misses - second.misses),
        (2, 1)
    );
    assert_ne!(image, updated);
    Ok(())
}

#[test]
fn rounded_scroll_clip_reveals_previously_hidden_ink_on_hits() -> Result {
    let (_guard, ctx) = setup()?;
    let (mut scene, root) = scene()?;
    let clip = add(
        &mut scene,
        root,
        NodeKind::Clip(Clip::RoundedRect(
            Rect::new(10., 10., 88., 68.),
            CornerRadii::uniform(8.),
        )),
    )?;
    let scroll = add(&mut scene, clip, placement(1., 0., 0.))?;
    let panel = layer(&mut scene, scroll)?;
    for i in 0..12 {
        let y = f64::from(i) * 10.;
        add(
            &mut scene,
            panel,
            fill(Rect::new(0., y, 100., y + 10.), 70 + i * 10),
        )?;
    }
    let (mut last, mut previous) = compare(&ctx, &scene, root, 1)?;
    for y in [-11., -38., 5.] {
        scene.replace(scroll, placement(1., 0., y))?;
        let (stats, image) = compare(&ctx, &scene, root, 1)?;
        assert_eq!((stats.hits - last.hits, stats.misses - last.misses), (1, 0));
        assert_ne!(previous, image);
        previous = image;
        last = stats;
    }
    Ok(())
}

#[test]
fn fractional_hairline_and_text_bypass_until_pixel_alignment_returns() -> Result {
    let (_guard, ctx) = setup()?;
    let (mut scene, root) = scene()?;
    let transform = add(&mut scene, root, placement(1., 0., 0.))?;
    let panel = layer(&mut scene, transform)?;
    add(&mut scene, panel, glyph(5., 15.))?;
    add(
        &mut scene,
        panel,
        NodeKind::Draw(Primitive::Stroke(
            Rect::new(1.5, 1.5, 25.5, 25.5),
            CornerRadii::default(),
            1.,
            Brush::Solid(color(100)),
        )),
    )?;
    for (scale, x, y) in [(1., 0.35, 0.65), (2., 0.25, 0.75), (1.5, 0.25, 0.75)] {
        scene.replace(transform, placement(scale, 0., 0.))?;
        let before = ctx.layer_cache_stats()?;
        let (integer, _) = compare(&ctx, &scene, root, 1)?;
        assert_eq!(
            (integer.misses - before.misses, integer.hits - before.hits),
            (1, 0)
        );
        scene.replace(transform, placement(scale, x, y))?;
        let before = ctx.layer_cache_stats()?;
        let (fractional, _) = compare(&ctx, &scene, root, 0)?;
        assert_eq!(
            (
                fractional.bypasses - before.bypasses,
                fractional.hits - before.hits
            ),
            (1, 0)
        );
        scene.replace(transform, placement(scale, 4., 6.))?;
        let (settled, _) = compare(&ctx, &scene, root, 1)?;
        assert_eq!(settled.hits - fractional.hits, 1);
    }
    Ok(())
}

#[test]
fn budget_evicts_least_recently_used_and_pins_current_frame() -> Result {
    let (_guard, ctx) = setup()?;
    let (mut scene, root) = scene()?;
    let budget = 2 * 16 * 16 * 8;
    ctx.set_layer_cache_budget(budget)?;
    let mut panels = Vec::new();
    for i in 0..3 {
        let panel = layer(&mut scene, root)?;
        panels.push(panel);
        let x = f64::from(i) * 20.;
        add(&mut scene, panel, fill(Rect::new(x, 2., x + 16., 18.), 90))?;
    }
    compare(&ctx, &scene, panels[0], 1)?;
    compare(&ctx, &scene, panels[1], 1)?;
    compare(&ctx, &scene, panels[0], 1)?;
    let before = ctx.layer_cache_stats()?;
    let (third, _) = compare(&ctx, &scene, panels[2], 1)?;
    assert_eq!(third.evictions - before.evictions, 1);
    let (all, _) = compare(&ctx, &scene, root, 1)?;
    assert_eq!((all.hits - third.hits, all.resident_bytes), (2, budget));
    let (oldest, _) = compare(&ctx, &scene, panels[1], 1)?;
    assert_eq!(oldest.misses - all.misses, 1);
    ctx.set_layer_cache_budget(0)?;
    let empty = ctx.layer_cache_stats()?;
    assert_eq!((empty.resident_bytes, empty.resident_layers), (0, 0));
    Ok(())
}

#[cfg(feature = "gpu")]
#[test]
fn new_external_publication_invalidates_an_unchanged_scene() -> Result {
    use oxiview_app::gpu::{GpuContext, TextureTripleBuffer, wgpu};
    use oxiview_base::TextureEncoding;
    let (_guard, ctx) = setup()?;
    let gpu = GpuContext::acquire()?;
    let size = PixelSize {
        width: 1,
        height: 1,
    };
    let (mut producer, consumer) = TextureTripleBuffer::create(&gpu, size, TextureEncoding::Srgb)?;
    let (mut scene, root) = scene()?;
    let panel = layer(&mut scene, root)?;
    let draw = add(
        &mut scene,
        panel,
        NodeKind::Draw(Primitive::ExternalTexture(
            Rect::new(0., 0., 20., 20.),
            consumer.latest().1,
        )),
    )?;
    for color in [[255, 0, 0, 255], [0, 255, 0, 255]] {
        let texture = producer.back_texture(&gpu)?.texture();
        gpu.queue().write_texture(
            texture.as_image_copy(),
            &color,
            wgpu::TexelCopyBufferLayout::default(),
            texture.size(),
        );
        producer.publish_with_fallback(&gpu, RgbaImage::new(size, color.to_vec())?)?;
        let before = ctx.layer_cache_stats()?;
        let frame = ctx.render(&scene, root, SIZE)?;
        assert_eq!(ctx.layer_cache_stats()?.misses - before.misses, 1);
        assert_eq!(&frame.pixels()[..4], color);
        // The GPU scene stays untouched while the CPU snapshot takes the matching fallback.
        let mut cpu_scene = scene.clone();
        cpu_scene.replace(
            draw,
            NodeKind::Draw(Primitive::ExternalTexture(
                Rect::new(0., 0., 20., 20.),
                consumer.latest().1,
            )),
        )?;
        close(&frame, &CpuRenderer.render(&cpu_scene, root, SIZE)?, 3);
        assert_eq!(frame, ctx.render(&scene, root, SIZE)?);
        assert_eq!(ctx.layer_cache_stats()?.hits - before.hits, 1);
        ctx.set_layer_cache_enabled(false)?;
        assert_eq!(frame, ctx.render(&scene, root, SIZE)?);
        ctx.set_layer_cache_enabled(true)?;
    }
    Ok(())
}

#[test]
fn backdrop_samples_cached_layer_and_fresh_scratch_after_scene_changes() -> Result {
    let (_guard, ctx) = setup()?;
    let (mut scene, root) = scene()?;
    let panel = layer(&mut scene, root)?;
    add(&mut scene, panel, fill(Rect::new(0., 0., 60., 60.), 70))?;
    compare(&ctx, &scene, root, 1)?;
    let blur = add(
        &mut scene,
        root,
        NodeKind::Draw(Primitive::BackdropBlur {
            rect: Rect::new(30., 20., 90., 60.),
            radii: CornerRadii::default(),
            sigma: 3.,
        }),
    )?;
    let (before, frame) = compare(&ctx, &scene, root, 1)?;
    let (hit, again) = compare(&ctx, &scene, root, 1)?;
    assert_eq!(hit.hits - before.hits, 1);
    assert_eq!(frame, again);
    assert!(frame.pixels()[(30 * 120 + 59) * 4] > 70);
    scene.replace(root, NodeKind::Transform(Affine::IDENTITY))?;
    compare(&ctx, &scene, root, 1)?;
    scene.remove(blur)?;
    compare(&ctx, &scene, root, 1)?;
    Ok(())
}

#[test]
fn ui_integer_placement_scroll_reuses_rows_inside_overflow_clip() -> Result {
    use oxiview_base::Size;
    use oxiview_core::{UiTree, node};
    use oxiview_style::{Length, Overflow, Position, Style};
    let (_guard, ctx) = setup()?;
    let mut tree = UiTree::new()?;
    let area = |x, y, w, h| {
        let mut style = Style::default();
        style.layout.position = Position::Absolute;
        style.layout.inset.left = Length::Points(x);
        style.layout.inset.top = Length::Points(y);
        style.layout.width = Length::Points(w);
        style.layout.height = Length::Points(h);
        style
    };
    tree.set_style(
        tree.root(),
        Style {
            background: color(200),
            ..Default::default()
        },
    )?;
    let viewport = tree.append(
        tree.root(),
        Style {
            overflow: Overflow::Clip,
            border_radii: CornerRadii::uniform(8.),
            ..area(8., 8., 60., 50.)
        },
    )?;
    let panel = tree.mount(
        viewport,
        node().style(area(0., 0., 60., 110.)).repaint_boundary(),
    )?;
    for i in 0..10 {
        tree.append(
            panel,
            Style {
                background: color(70 + i * 10),
                ..area(0., f64::from(i) * 11., 60., 11.)
            },
        )?;
    }
    tree.set_scroll_content_extent(viewport, Size::new(60., 110.))?;
    let mut last_image = None;
    for offset in [0., 7., 28., 44.] {
        let mut placed = area(0., 0., 60., 110.);
        placed.transform = Affine::new([1., 0., 0., 1., 0., -offset]);
        tree.set_style(panel, placed)?;
        let frame = tree.paint(Size::new(120., 90.), 1.)?;
        let before = ctx.layer_cache_stats()?;
        let (stats, image) = compare(&ctx, &frame.scene, frame.root, 1)?;
        if let Some(last) = last_image {
            assert_eq!(
                (stats.hits - before.hits, stats.misses - before.misses),
                (1, 0)
            );
            assert_ne!(last, image);
        }
        last_image = Some(image);
    }
    // An actual viewport offset must have the same cache behavior as a translation.
    tree.set_style(panel, area(0., 0., 60., 110.))?;
    for offset in [18., 11., 11.25, 0.] {
        tree.set_scroll_offset(viewport, Point::new(0., offset))?;
        let frame = tree.paint(Size::new(120., 90.), 1.)?;
        let before = ctx.layer_cache_stats()?;
        let (stats, scrolled) = compare(&ctx, &frame.scene, frame.root, 1)?;
        assert_ne!(Some(&scrolled), last_image.as_ref());
        last_image = Some(scrolled);
        assert_eq!(stats.misses, before.misses, "offset {offset}");
        if offset.fract() == 0. {
            assert_eq!(stats.hits - before.hits, 1);
        } else {
            assert_eq!(stats.bypasses - before.bypasses, 1);
        }
    }
    Ok(())
}

#[test]
fn empty_ink_is_reusable_and_oversized_unclipped_ink_draws_directly() -> Result {
    let (_guard, ctx) = setup()?;
    let (mut scene, root) = scene()?;
    let empty = layer(&mut scene, root)?;
    add(
        &mut scene,
        empty,
        NodeKind::Draw(Primitive::Fill(
            Rect::new(0., 0., 5000., 5.),
            CornerRadii::default(),
            Brush::Solid(Color::from_rgba8(0, 0, 0, 0)),
        )),
    )?;
    let clip = add(
        &mut scene,
        root,
        NodeKind::Clip(Clip::Rect(Rect::new(0., 0., 40., 40.))),
    )?;
    let large = layer(&mut scene, clip)?;
    add(&mut scene, large, fill(Rect::new(0., 0., 5000., 8.), 150))?;
    let before = ctx.layer_cache_stats()?;
    let (first, _) = compare(&ctx, &scene, root, 1)?;
    assert_eq!(
        (
            first.misses - before.misses,
            first.bypasses - before.bypasses
        ),
        (1, 1)
    );
    assert_eq!((first.resident_bytes, first.resident_layers), (0, 1));
    let (second, _) = compare(&ctx, &scene, root, 1)?;
    assert_eq!(second.hits - first.hits, 1);
    Ok(())
}
