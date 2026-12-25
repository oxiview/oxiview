//! Filters bounded device-pixel tiles in premultiplied linear light. The
//! horizontal pass includes the vertical halo so only the visible output
//! rectangle needs a second pass.

use crate::{Error, PixelSize};
use oxiview_scene::GaussianKernel;
use std::sync::LazyLock;
use vello_cpu::color::{ColorSpace, Srgb};
use vello_cpu::{LinearImages, RenderContext, Resources, kurbo};

type Pixel = [f32; 4];

static DECODE_SRGB: LazyLock<[f32; 256]> =
    LazyLock::new(|| std::array::from_fn(|i| Srgb::to_linear_srgb([i as f32 / 255.0; 3])[0]));

pub(super) struct Raster {
    width: usize,
    height: usize,
    bytes: Vec<u8>,
}

pub(super) struct Tile {
    pub(super) bounds: kurbo::Rect,
    pub(super) pixels: Vec<Pixel>,
}

impl Raster {
    pub(super) fn read(context: &RenderContext, images: &LinearImages<'_>) -> Result<Self, Error> {
        let width = usize::from(context.width());
        let height = usize::from(context.height());
        let mut bytes = vec![0; width * height * 4];
        if !context.render_linear(&mut bytes, &mut Resources::new(), images) {
            return Err(Error::InvalidSize(PixelSize {
                width: context.width().into(),
                height: context.height().into(),
            }));
        }
        Ok(Self {
            width,
            height,
            bytes,
        })
    }

    pub(super) fn bounds(&self) -> kurbo::Rect {
        kurbo::Rect::new(0.0, 0.0, self.width as f64, self.height as f64)
    }

    pub(super) fn alpha_channel(&self) -> Vec<f32> {
        self.bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| f32::from(p[3]) / 255.0)
            .collect()
    }

    pub(super) fn ink_bounds(&self) -> Option<kurbo::Rect> {
        let mut result = None::<kurbo::Rect>;
        for (y, row) in self
            .bytes
            .as_chunks::<4>()
            .0
            .chunks_exact(self.width)
            .enumerate()
        {
            if let (Some(left), Some(right)) = (
                row.iter().position(|p| p[3] != 0),
                row.iter().rposition(|p| p[3] != 0),
            ) {
                let ink =
                    kurbo::Rect::new(left as f64, y as f64, (right + 1) as f64, (y + 1) as f64);
                result = Some(result.map_or(ink, |r| r.union(ink)));
            }
        }
        result
    }

    pub(super) fn tile(&self, bounds: kurbo::Rect) -> Tile {
        let decode = &*DECODE_SRGB;
        let mut pixels = Vec::with_capacity(bounds.width() as usize * bounds.height() as usize);
        for y in bounds.y0 as usize..bounds.y1 as usize {
            let row = &self.bytes.as_chunks::<4>().0[y * self.width..];
            for &[r, g, b, alpha] in &row[bounds.x0 as usize..bounds.x1 as usize] {
                let a = f32::from(alpha) / 255.0;
                pixels.push([
                    decode[usize::from(r)] * a,
                    decode[usize::from(g)] * a,
                    decode[usize::from(b)] * a,
                    a,
                ]);
            }
        }
        Tile { bounds, pixels }
    }

    pub(super) fn filter(
        &self,
        bounds: kurbo::Rect,
        kernels: &[GaussianKernel; 2],
    ) -> Option<Tile> {
        if bounds.is_zero_area() {
            return None;
        }
        let bounds = bounds.expand();
        let [horizontal, vertical] = kernels;
        let source = self.tile(
            bounds
                .inflate(horizontal.radius() as f64, vertical.radius() as f64)
                .intersect(self.bounds()),
        );
        let row_width = source.bounds.width() as usize;
        let start_x = (bounds.x0 - source.bounds.x0) as usize;
        let start_y = (bounds.y0 - source.bounds.y0) as usize;
        let width = bounds.width() as usize;
        let rows = source.bounds.height() as usize;
        let mut intermediate = Vec::with_capacity(width * rows);
        for row in source.pixels.chunks_exact(row_width) {
            for x in start_x..start_x + width {
                intermediate.push(convolve(horizontal, x, row_width, |i| row[i]));
            }
        }
        let height = bounds.height() as usize;
        let mut pixels = Vec::with_capacity(width * height);
        for y in start_y..start_y + height {
            for x in 0..width {
                pixels.push(convolve(vertical, y, rows, |i| intermediate[i * width + x]));
            }
        }
        Some(Tile { bounds, pixels })
    }
}

fn convolve(
    kernel: &GaussianKernel,
    index: usize,
    len: usize,
    sample: impl Fn(usize) -> Pixel,
) -> Pixel {
    let weights = kernel.weights();
    let mut sum = sample(index).map(|v| v * weights[0]);
    for (offset, &weight) in weights.iter().enumerate().skip(1) {
        let lo = sample(index.saturating_sub(offset));
        let hi = sample((index + offset).min(len - 1));
        for c in 0..4 {
            sum[c] += (lo[c] + hi[c]) * weight;
        }
    }
    sum
}
