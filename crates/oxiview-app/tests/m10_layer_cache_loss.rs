//! Owns the process-wide simulated device loss so concurrent GPU tests keep their generation.

use oxiview_base::{Color, CornerRadii, LayerId, PixelSize, Rect};
use oxiview_render_wgpu::RenderContext;
use oxiview_scene::{Brush, NodeKind, Primitive, Scene};

#[test]
fn replacement_device_rebuilds_cached_pixels() -> Result<(), Box<dyn std::error::Error>> {
    let ctx = RenderContext::new()?;
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Layer(LayerId::allocate()))?;
    let size = PixelSize {
        width: 16,
        height: 16,
    };
    scene.insert(
        Some(root),
        0,
        NodeKind::Draw(Primitive::Fill(
            Rect::new(0., 0., 16., 16.),
            CornerRadii::default(),
            Brush::Solid(Color::from_rgba8(40, 60, 80, 255)),
        )),
    )?;
    let before = ctx.render(&scene, root, size)?;
    ctx.set_layer_cache_enabled(false)?;
    assert_eq!(before, ctx.render(&scene, root, size)?);
    ctx.set_layer_cache_enabled(true)?;
    assert_eq!(ctx.render(&scene, root, size)?, before);
    assert_eq!(ctx.layer_cache_stats()?.hits, 1);
    ctx.simulate_device_loss()?;
    assert_eq!(ctx.layer_cache_stats()?, Default::default());
    assert_eq!(ctx.render(&scene, root, size)?, before);
    let rebuilt = ctx.layer_cache_stats()?;
    assert_eq!(
        (rebuilt.misses, rebuilt.hits, rebuilt.resident_layers),
        (1, 0, 1)
    );
    Ok(())
}
