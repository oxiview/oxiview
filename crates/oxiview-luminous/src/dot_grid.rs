//! Retain the small, immobile dots as one transparent 2x surface. Only the
//! surrounding content animates. Scrolling and the DAG loupe reuse the image.

use crate::LuminousPalette;
use oxiview_base::{PixelSize, Rect, RgbaImage, Size};
use oxiview_core::{UiError, View, node};
use oxiview_scene::Primitive;
use oxiview_style::{Edges, LayoutStyle, Length, Position, Style};

/// Decorative dot fields for the light field and node graph.
#[derive(Clone, Copy)]
pub enum DotGrid {
    /// Soft radial falloff on a 22-point grid.
    Aurora,
    /// Uniform 20-point grid behind the draggable graph.
    Diagram,
}

impl DotGrid {
    /// Fills the parent box without accepting input or changing its layout.
    pub fn view(self, palette: LuminousPalette) -> View {
        let mut previous = None;
        node()
            .style(Style {
                hit_test: false,
                layout: LayoutStyle {
                    position: Position::Absolute,
                    inset: Edges::all(Length::Points(0.)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_layout_change(move |tree, id, bounds| {
                let size = bounds.size();
                if previous != Some(size) {
                    let content = self.paint(size, palette)?;
                    tree.set_content(id, content)?;
                    previous = Some(size);
                }
                Ok(())
            })
    }

    fn paint(self, size: Size, palette: LuminousPalette) -> Result<Vec<Primitive>, UiError> {
        let (pitch, cols, rows) = match self {
            Self::Aurora => (22usize, 72, 48),
            Self::Diagram => (20, 64, 32),
        };
        let width = (size.width().ceil() as usize).min(pitch * cols);
        let height = (size.height().ceil() as usize).min(pitch * rows);
        if width < pitch / 2 + 1 || height < pitch / 2 + 1 {
            return Ok(Vec::new());
        }
        let mut pixels = vec![0u8; width * height * 16];
        let [r, g, b, alpha] = palette.grid_dot.to_srgb();
        let byte = |c: f32| (c * 255.).round() as u8;
        let (r, g, b) = (byte(r), byte(g), byte(b));
        // Each entry is the fractional area of a unit texel under a circle
        // of radius two, mirrored around the centre of the four-texel dot.
        let coverage = [
            [0.315, 0.913, 0.913, 0.315],
            [0.913, 1., 1., 0.913],
            [0.913, 1., 1., 0.913],
            [0.315, 0.913, 0.913, 0.315],
        ];
        for y in (11..height).step_by(pitch) {
            for x in (11..width).step_by(pitch) {
                let a = match self {
                    Self::Aurora => {
                        let d = ((x as f64 / size.width() - 0.5) / 0.8)
                            .hypot((y as f64 / size.height() - 0.4) / 0.7);
                        (0.09 * ((1. - d) / 0.75).clamp(0., 1.)) as f32
                    }
                    Self::Diagram => alpha,
                };
                for (j, row) in coverage.iter().enumerate() {
                    let start = ((2 * y - 2 + j) * 2 * width + 2 * x - 2) * 4;
                    for (texel, area) in pixels[start..start + 16]
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(row)
                    {
                        texel.copy_from_slice(&[r, g, b, byte(a * area)]);
                    }
                }
            }
        }
        let image = RgbaImage::new(
            PixelSize {
                width: (width * 2) as u32,
                height: (height * 2) as u32,
            },
            pixels,
        )
        .map_err(|error| UiError::View(error.to_string()))?;
        Ok(vec![Primitive::Image(
            Rect::new(0., 0., width as f64, height as f64),
            image,
        )])
    }
}
