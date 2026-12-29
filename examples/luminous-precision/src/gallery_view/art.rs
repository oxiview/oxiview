//! Lossless reference artwork for the still gallery.

use crate::app::to_ui_err;
use oxiview::style::{LayoutStyle, Length, Style};
use oxiview::{PixelSize, RgbaImage, UiError, View, image};
use std::{io::Cursor, sync::OnceLock};

const SCREENS: [&[u8]; 3] = [
    include_bytes!("art/01-showcase-stage.png"),
    include_bytes!("art/02-telemetry-workbench.png"),
    include_bytes!("art/03-command-and-controls.png"),
];
type Asset = OnceLock<Result<RgbaImage, String>>;

pub(super) fn still(screen: usize) -> Result<View, UiError> {
    let pixels = gallery(screen)?;
    let ratio = f64::from(pixels.width()) / f64::from(pixels.height());
    Ok(image(pixels).contain().build().style(Style {
        layout: LayoutStyle {
            width: Length::Percent(1.0),
            aspect_ratio: Some(ratio),
            flex_shrink: 0.0,
            ..Default::default()
        },
        ..Default::default()
    }))
}

fn gallery(index: usize) -> Result<RgbaImage, UiError> {
    static CACHE: [Asset; 3] = [const { OnceLock::new() }; 3];
    let index = index.min(2);
    CACHE[index]
        .get_or_init(|| decode(SCREENS[index]))
        .clone()
        .map_err(to_ui_err)
}

fn decode(bytes: &[u8]) -> Result<RgbaImage, String> {
    let mut reader = png::Decoder::new(Cursor::new(bytes))
        .read_info()
        .map_err(|e| e.to_string())?;
    let mut data = vec![0; reader.output_buffer_size().ok_or("Invalid artwork size")?];
    let info = reader.next_frame(&mut data).map_err(|e| e.to_string())?;
    data.truncate(info.buffer_size());
    if info.bit_depth != png::BitDepth::Eight {
        return Err("Expected 8-bit artwork".into());
    }
    let rgba = match info.color_type {
        png::ColorType::Rgba => data,
        png::ColorType::Rgb => {
            let mut rgba = Vec::with_capacity(data.len() / 3 * 4);
            for pixel in data.as_chunks::<3>().0 {
                rgba.extend_from_slice(pixel);
                rgba.push(255);
            }
            rgba
        }
        _ => return Err("Expected RGB or RGBA artwork".into()),
    };
    RgbaImage::new(
        PixelSize {
            width: info.width,
            height: info.height,
        },
        rgba,
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_artwork_has_full_resolution_and_opaque_alpha() {
        for (index, height) in [2490, 2048, 2048].into_iter().enumerate() {
            let source = gallery(index).expect("decode screen");
            assert_eq!((source.width(), source.height()), (2560, height));
            assert!(
                source
                    .pixels()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|pixel| pixel[3] == 255)
            );
        }
    }
}
