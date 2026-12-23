//! CPU presentation converts straight sRGB pixels on the window thread. Only
//! the HWND owner submits the completed bitmap and handles WM_PAINT replay.

use oxiview_base::RgbaImage;
#[cfg(windows)]
mod gdi;
#[cfg(windows)]
pub use gdi::CpuSurface;
#[cfg(windows)]
pub(crate) use gdi::paint;

#[derive(Default)]
pub(crate) struct Bitmap {
    width: i32,
    height: i32,
    bytes: Vec<u8>,
}

impl Bitmap {
    fn update(&mut self, image: &RgbaImage) -> bool {
        let (Ok(width), Ok(height)) = (i32::try_from(image.width()), i32::try_from(image.height()))
        else {
            return false;
        };
        if width == 0 || height == 0 {
            return false;
        }
        self.width = width;
        self.height = height;
        self.bytes.clear();
        self.bytes.reserve(image.pixels().len());
        for &[r, g, b, a] in image.pixels().as_chunks::<4>().0 {
            // GDI BI_RGB is opaque. Composite over black like the opaque swapchain.
            let channel = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
            self.bytes
                .extend_from_slice(&[channel(b), channel(g), channel(r), 255]);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxiview_base::PixelSize;
    #[test]
    fn bitmap_premultiplies_and_swizzles_top_down() -> Result<(), oxiview_base::Error> {
        let mut bitmap = Bitmap::default();
        assert!(bitmap.update(&RgbaImage::new(
            PixelSize {
                width: 1,
                height: 2
            },
            vec![255, 2, 0, 128, 7, 8, 9, 255]
        )?));
        assert_eq!(bitmap.bytes, [0, 1, 128, 255, 9, 8, 7, 255]);
        assert!(!bitmap.update(&RgbaImage::new(
            PixelSize {
                width: 0,
                height: 0
            },
            vec![]
        )?));
        Ok(())
    }
}
