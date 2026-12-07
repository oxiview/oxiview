//! Compare composed frame textures against software projection and measure chrome reuse.

use crate::{Result, app::SIZE, chrome::Actions, minerals::Camera, pages};
use oxiview::{
    FramePolicy, LayerId, PixelSize, UiTree,
    gpu::{GpuContext, GpuError},
    headless::render_headless_scene,
    style::Theme,
    text::TextSystem,
    window::{FrameKind, FrameTiming},
};
use oxiview_render_wgpu::RenderContext;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

fn viewport(gpu: bool, layer: LayerId, camera: Rc<Cell<Camera>>) -> Result<UiTree> {
    let mut fonts = TextSystem::without_system_fonts();
    fonts.register_font(
        include_bytes!("../../../crates/oxiview-text/tests/fonts/NotoSans.ttf").to_vec(),
    )?;
    let mut tree = UiTree::with_text_system(Rc::new(RefCell::new(fonts)))?;
    tree.set_theme(Theme::from_toml(include_str!("theme.toml"))?)?;
    pages::viewport_page(&mut tree, layer, camera, gpu, &Actions::default())?;
    Ok(tree)
}

#[test]
fn rotating_frame_texture_refreshes_facets_and_reuses_static_chrome() -> Result<()> {
    match GpuContext::acquire() {
        Ok(_) => {}
        Err(GpuError::NoAdapter(_)) => return Ok(()),
        Err(e) => return Err(e.into()),
    }
    let render = RenderContext::new()?;
    let size = PixelSize {
        width: SIZE.width() as u32,
        height: SIZE.height() as u32,
    };
    let camera: Rc<Cell<Camera>> = Rc::default();
    let layer = LayerId::allocate();
    let mut gpu = viewport(true, layer, camera.clone())?;
    let mut cpu = viewport(false, layer, camera.clone())?;
    let mut images = Vec::new();
    for (i, pose) in [
        Camera::default(),
        Camera {
            yaw: 1.4,
            pitch: 0.85,
        },
    ]
    .into_iter()
    .enumerate()
    {
        camera.set(pose);
        let timing = FrameTiming {
            kind: FrameKind::Vsync,
            refresh_interval: Duration::from_millis(16),
            predicted_presentation_timestamp: Duration::from_millis(16 * i as u64),
        };
        let policy = FramePolicy::ContinuousLayer(layer);
        let before = render.layer_cache_stats()?;
        let frame = gpu.paint_frame(SIZE, 1., timing, policy)?;
        let actual = render.render(&frame.scene, frame.root, size)?;
        let expected = render_headless_scene(&cpu.paint_frame(SIZE, 1., timing, policy)?, size)?;
        if i != 0 {
            let after = render.layer_cache_stats()?;
            assert!(
                after.hits >= before.hits + 2,
                "Static title and controls missed the GPU cache: {before:?} -> {after:?}"
            );
        }
        // Compare the mesh region with a margin around renderer-specific glyph and blur edges.
        let crop = |image: &oxiview::RgbaImage| {
            (162..460)
                .flat_map(|y| {
                    let row = y * size.width as usize;
                    image.pixels().as_chunks::<4>().0[row + 210..row + 835]
                        .iter()
                        .copied()
                })
                .collect::<Vec<_>>()
        };
        let facets = crop(&actual);
        let reference = crop(&expected);
        let diff = facets
            .iter()
            .zip(reference)
            .filter(|(a, b)| a.iter().zip(b).any(|(x, y)| x.abs_diff(*y) > 3))
            .count();
        assert!(
            diff < facets.len() / 100,
            "{diff} composed pixels differ from the software projection"
        );
        images.push(facets);
    }
    assert!(
        images[0] != images[1],
        "Rotating the GPU camera reused a stale texture"
    );
    Ok(())
}
