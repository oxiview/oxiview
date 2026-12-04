//! Headless equivalent of compositing a transparent native canvas over a separate surface.

use oxiview_base::{PixelSize, RgbaImage};
use oxiview_render_cpu::{CpuRenderer, Renderer};
use oxiview_window::{Error, PaintedScene, PaintedUnderlay};

pub(super) fn render(
    renderer: &mut CpuRenderer,
    scene: &PaintedScene,
    size: PixelSize,
) -> Result<RgbaImage, Error> {
    let ui = renderer
        .render(&scene.scene, scene.root, size)
        .map_err(|e| Error::Present(e.to_string()))?;
    let Some(underlay) = &scene.underlay else {
        return Ok(ui);
    };
    composite(ui, underlay, size)
}

fn composite(
    ui: RgbaImage,
    underlay: &PaintedUnderlay,
    size: PixelSize,
) -> Result<RgbaImage, Error> {
    let [left, top, right, bottom] = underlay.rect.edges().map(|edge| edge * underlay.scale);
    let image = underlay
        .fallback
        .as_ref()
        .filter(|i| i.width() > 0 && i.height() > 0)
        .unwrap_or_else(|| RgbaImage::external_texture_placeholder());
    let mut pixels = ui.pixels().to_vec();
    let source = image.pixels().as_chunks::<4>().0;
    for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (index % size.width as usize) as f64 + 0.5;
        let y = (index / size.width as usize) as f64 + 0.5;
        if x < left || x >= right || y < top || y >= bottom || pixel[3] == 255 {
            continue;
        }
        let sx = ((x - left) / (right - left) * f64::from(image.width())) as usize;
        let sy = ((y - top) / (bottom - top) * f64::from(image.height())) as usize;
        if let Some(background) = source.get(sy * image.width() as usize + sx) {
            blend(pixel, *background);
        }
    }
    RgbaImage::new(size, pixels).map_err(|e| Error::Present(e.to_string()))
}

// Core Animation composites the two independently rendered surfaces in display sRGB.
fn blend(ui: &mut [u8; 4], background: [u8; 4]) {
    let foreground = u32::from(ui[3]) * 255;
    let behind = u32::from(background[3]) * (255 - u32::from(ui[3]));
    let alpha = foreground + behind;
    if alpha == 0 {
        return;
    }
    for (channel, back) in ui.iter_mut().zip(background).take(3) {
        *channel = ((u32::from(*channel) * foreground + u32::from(back) * behind + alpha / 2)
            / alpha) as u8;
    }
    ui[3] = ((alpha + 127) / 255) as u8;
}
