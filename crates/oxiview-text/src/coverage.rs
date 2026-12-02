//! Compensates small dark outline masks for subsequent linear-light compositing.

use crate::{GlyphKey, RasterSource};
use oxiview_base::Color;
use std::sync::LazyLock;

const FULL_STRENGTH_PPEM: f32 = 14.0;
const MAX_PPEM: f32 = 36.0;
const MAX_LUMINANCE: f32 = 0.45;
const PEAK_GAMMA: f32 = 1.32;

// Share the peak curve across cache misses. Interpolating from the original
// coverage preserves monotonicity and leaves empty counters and solid ink exact.
static PEAK_BOOST: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let sample = i as f32;
        (sample / 255.0).powf(1.0 / PEAK_GAMMA) * 255.0 - sample
    })
});

pub(super) fn darken_outline_mask(mask: &mut [u8], key: &GlyphKey) {
    let ppem = f32::from_bits(key.size);
    if key.source != RasterSource::Auto || !(0.0..MAX_PPEM).contains(&ppem) || key.color[3] == 0 {
        return;
    }
    let [r, g, b, a] = key.color;
    let [r, g, b, opacity] = Color::from_rgba8(r, g, b, a).to_linear();
    let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    if luminance >= MAX_LUMINANCE {
        return;
    }
    let size_weight = (MAX_PPEM - ppem.max(FULL_STRENGTH_PPEM)) / (MAX_PPEM - FULL_STRENGTH_PPEM);
    let smoothstep = |t: f32| t * t * (3.0 - 2.0 * t);
    let strength = smoothstep(1.0 - luminance / MAX_LUMINANCE) * smoothstep(size_weight) * opacity;
    let boost = &*PEAK_BOOST;
    for sample in mask {
        *sample += (boost[usize::from(*sample)] * strength).round() as u8;
    }
}
