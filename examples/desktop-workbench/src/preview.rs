//! PNG bytes for the system clipboard and decoded pixels for Scene painting.

use oxiview::window::{PixelSize, RgbaImage};
use std::io::Cursor;

#[derive(Clone)]
pub(super) struct Preview {
    pub(super) png: Vec<u8>,
    pub(super) image: RgbaImage,
}

impl Preview {
    pub(super) fn sample(palette: [[u8; 3]; 3]) -> crate::Result<Self> {
        let size = PixelSize {
            width: 144,
            height: 72,
        };
        let mut pixels = Vec::new();
        for y in 0..size.height {
            for x in 0..size.width {
                let [r, g, b] = if (x + 2 * y) % 88 < 24 {
                    palette[2]
                } else if x > 52 + y / 2 {
                    palette[1]
                } else {
                    palette[0]
                };
                pixels.extend_from_slice(&[r, g, b, 255]);
            }
        }
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, size.width, size.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&pixels)?;
        writer.finish()?;
        Ok(Self {
            png,
            image: RgbaImage::new(size, pixels)?,
        })
    }

    pub(super) fn decode(png: Vec<u8>) -> crate::Result<Self> {
        const MAX_DECODED: usize = 32 * 1024 * 1024;
        let mut decoder = png::Decoder::new(Cursor::new(&png));
        decoder.set_limits(png::Limits { bytes: MAX_DECODED });
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info()?;
        let size = PixelSize {
            width: reader.info().width,
            height: reader.info().height,
        };
        if u64::from(size.width) * u64::from(size.height) > (MAX_DECODED / 4) as u64 {
            return Err("PNG exceeds the clipboard preview size limit".into());
        }
        let length = reader
            .output_buffer_size()
            .ok_or("Invalid PNG dimensions")?;
        let mut buffer = vec![0; length];
        let frame = reader.next_frame(&mut buffer)?;
        let samples = &buffer[..frame.buffer_size()];
        let pixels = match frame.color_type {
            png::ColorType::Rgba => samples.to_vec(),
            png::ColorType::Rgb => samples
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect(),
            png::ColorType::GrayscaleAlpha => samples
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[0], p[0], p[1]])
                .collect(),
            png::ColorType::Grayscale => samples
                .iter()
                .flat_map(|&level| [level, level, level, 255])
                .collect(),
            png::ColorType::Indexed => return Err("PNG palette could not be expanded".into()),
        };
        drop(reader);
        Ok(Self {
            png,
            image: RgbaImage::new(size, pixels)?,
        })
    }
}
