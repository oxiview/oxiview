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
    bounds: kurbo::Rect,
    bytes: Vec<u8>,
}

pub(super) struct Tile {
    pub(super) bounds: kurbo::Rect,
    pub(super) pixels: Vec<Pixel>,
}

impl Raster {
    pub(super) fn read(context: &RenderContext, images: &LinearImages<'_>) -> Result<Self, Error> {
        Self::read_region(context, images, viewport(context))
    }

    pub(super) fn read_backdrop(
        context: &RenderContext,
        images: &LinearImages<'_>,
        output: kurbo::Rect,
        kernels: &[GaussianKernel; 2],
    ) -> Result<Self, Error> {
        // Include both convolution halos before cropping. Each band still reads
        // the result of all earlier bands in painter order.
        let bounds = filter_input(output.expand(), kernels, viewport(context));
        Self::read_region(context, images, bounds)
    }

    fn read_region(
        context: &RenderContext,
        images: &LinearImages<'_>,
        bounds: kurbo::Rect,
    ) -> Result<Self, Error> {
        let width = bounds.width() as u16;
        let height = bounds.height() as u16;
        let size = PixelSize {
            width: width.into(),
            height: height.into(),
        };
        let len = usize::from(width)
            .checked_mul(usize::from(height))
            .and_then(|pixels| pixels.checked_mul(4))
            .filter(|&n| n > 0)
            .ok_or(Error::InvalidSize(size))?;
        let mut bytes = vec![0; len];
        let region = [bounds.x0 as u16, bounds.y0 as u16, width, height];
        if !context.render_linear_region(&mut bytes, region, &mut Resources::new(), images) {
            return Err(Error::InvalidSize(size));
        }
        Ok(Self {
            width: usize::from(width),
            bounds,
            bytes,
        })
    }

    pub(super) fn bounds(&self) -> kurbo::Rect {
        self.bounds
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
        result.map(|r| r + self.bounds.origin().to_vec2())
    }

    pub(super) fn tile(&self, bounds: kurbo::Rect) -> Tile {
        let decode = &*DECODE_SRGB;
        let mut pixels = Vec::with_capacity(bounds.width() as usize * bounds.height() as usize);
        let local = bounds - self.bounds.origin().to_vec2();
        for y in local.y0 as usize..local.y1 as usize {
            let row = &self.bytes.as_chunks::<4>().0[y * self.width..];
            for &[r, g, b, alpha] in &row[local.x0 as usize..local.x1 as usize] {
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
        let source = self.tile(filter_input(bounds, kernels, self.bounds()));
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

fn viewport(context: &RenderContext) -> kurbo::Rect {
    kurbo::Rect::new(0.0, 0.0, context.width().into(), context.height().into())
}

fn filter_input(
    bounds: kurbo::Rect,
    kernels: &[GaussianKernel; 2],
    viewport: kurbo::Rect,
) -> kurbo::Rect {
    bounds
        .inflate(kernels[0].radius() as f64, kernels[1].radius() as f64)
        .intersect(viewport)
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

#[cfg(test)]
mod tests {
    use super::*;
    use oxiview_base::{Affine, Color};

    #[test]
    fn backdrop_unaligned_region_matches_full_raster_with_smaller_readback() -> Result<(), Error> {
        let mut context = RenderContext::new(257, 129);
        let images = LinearImages::default();
        for y in (0..129).step_by(5) {
            let color = Color::from_rgba8(20, 210, 120, 145);
            context.set_paint(crate::solid(color));
            let y = f64::from(y);
            context.fill_rect(&kurbo::Rect::new(19.0 + y, y, 245.0, y + 3.0));
        }
        let full = Raster::read(&context, &images)?;
        let kernels = GaussianKernel::for_transform(2.5, Affine::IDENTITY);
        for bounds in [
            kurbo::Rect::new(44.25, 37.5, 90.5, 60.75),
            kurbo::Rect::new(4.25, 0.0, 38.5, 20.0),
            kurbo::Rect::new(230.0, 108.5, 257.0, 129.0),
        ] {
            let cropped = Raster::read_backdrop(&context, &images, bounds, &kernels)?;
            assert!(cropped.bytes.len() < full.bytes.len() / 10);
            assert_eq!(
                cropped.tile(bounds.expand()).pixels,
                full.tile(bounds.expand()).pixels
            );
            let local = cropped.filter(bounds, &kernels).expect("visible region");
            let global = full.filter(bounds, &kernels).expect("visible region");
            assert_eq!(local.bounds, global.bounds);
            assert_eq!(local.pixels, global.pixels);
        }
        Ok(())
    }
}
