//! Lossless reference artwork for the still gallery.

use crate::app::to_ui_err;
use oxiview::style::{LayoutStyle, Length, Style};
use oxiview::{PixelSize, RgbaImage, UiError, View, image};
use std::io::Cursor;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::OnceLock;

#[cfg(not(target_arch = "wasm32"))]
const SCREENS: [&[u8]; 3] = [
    include_bytes!("art/01-showcase-stage.png"),
    include_bytes!("art/02-telemetry-workbench.png"),
    include_bytes!("art/03-command-and-controls.png"),
];
#[cfg(not(target_arch = "wasm32"))]
type Asset = OnceLock<Result<RgbaImage, String>>;

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn still(screen: usize, _: &super::StudioState) -> Result<View, UiError> {
    Ok(frame(gallery(screen)?))
}

fn frame(pixels: RgbaImage) -> View {
    let ratio = f64::from(pixels.width()) / f64::from(pixels.height());
    frame_with_ratio(pixels, ratio)
}

fn frame_with_ratio(pixels: RgbaImage, ratio: f64) -> View {
    image(pixels).contain().build().style(Style {
        layout: LayoutStyle {
            width: Length::Percent(1.0),
            aspect_ratio: Some(ratio),
            flex_shrink: 0.0,
            ..Default::default()
        },
        ..Default::default()
    })
}

#[cfg(not(target_arch = "wasm32"))]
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

#[cfg(target_arch = "wasm32")]
#[derive(Default)]
pub(crate) struct Artwork {
    pub(crate) loader: std::cell::OnceCell<js_sys::Function>,
    images: [std::cell::OnceCell<RgbaImage>; 3],
}

#[cfg(target_arch = "wasm32")]
impl Artwork {
    async fn fetch(&self, index: usize) -> Option<RgbaImage> {
        use wasm_bindgen::{JsCast, JsValue};
        let promise = self
            .loader
            .get()?
            .call1(&JsValue::UNDEFINED, &JsValue::from(index as u32))
            .ok()?
            .dyn_into::<js_sys::Promise>()
            .ok()?;
        let data = wasm_bindgen_futures::JsFuture::from(promise)
            .await
            .ok()?
            .dyn_into::<js_sys::Uint8Array>()
            .ok()?;
        let image = decode(&data.to_vec()).ok()?;
        let _ = self.images[index].set(image.clone());
        Some(image)
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) fn still(screen: usize, state: &super::StudioState) -> Result<View, UiError> {
    use oxiview::{
        ReactiveError,
        luminous::{LuminousTypeRole, luminous_text_style},
        spawn_local,
        style::Position,
        text,
    };
    let index = screen.min(2);
    let artwork = state.artwork.clone();
    if let Some(pixels) = artwork.images[index].get() {
        return Ok(frame(pixels.clone()));
    }
    let lang = state.lang();
    let style = luminous_text_style(LuminousTypeRole::Body, state.palette().text_secondary);
    // Keep the original layout while the request is in flight. The slot owns
    // the task so a later tab change retires both the task and its callback.
    let message = text(
        lang.text("Opening original artwork…", "正在打开原稿…"),
        style,
    )
    .style(Style {
        layout: LayoutStyle {
            position: Position::Absolute,
            ..Default::default()
        },
        ..Default::default()
    })
    .on_binding(move |id, sender| {
        spawn_local(async move {
            let loaded = artwork.fetch(index).await;
            sender
                .update(id, move |tree| {
                    if let Some(pixels) = loaded {
                        let host = tree.parent(id)?.ok_or(UiError::StaleNode)?;
                        tree.set_image(host, pixels)?;
                        tree.set_visible(id, false)?;
                    } else {
                        tree.set_text(
                            id,
                            lang.text(
                                "Artwork unavailable. Switch views to retry.",
                                "原稿暂不可用，请切换后重试。",
                            ),
                        )?;
                    }
                    Ok(())
                })
                .map_err(|e| ReactiveError::User(e.to_string()))
        })
        .map_err(to_ui_err)?;
        Ok(())
    });
    let empty = RgbaImage::new(
        PixelSize {
            width: 1,
            height: 1,
        },
        vec![0; 4],
    )
    .map_err(to_ui_err)?;
    let ratio = 2560. / if index == 0 { 2490. } else { 2048. };
    Ok(frame_with_ratio(empty, ratio).child(message))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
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
