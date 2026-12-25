//! Procedural high-dynamic-range scenic alpine wallpaper renderer for [`super::ClearGlassStudio`].
//!
//! Deterministically synthesizes multi-tonal photographic-grade landscapes (bright cream-blue sky,
//! golden sunlit alpine ridges, deep layered emerald pine silhouettes, and glacial lake
//! reflections) so frosted and clear liquid glass sidebars refract rich luminance contrast.

use oxiview_base::{PixelSize, RgbaImage};

/// Switchable procedural scenic wallpaper presets rendered behind [`super::ClearGlassStudio`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ScenicBackdropPreset {
    /// Bright cream-blue alpine sky, golden sunlit ridge, deep emerald pines, and glacial lake.
    #[default]
    AlpinePineRidge,
    /// Crisp glacier mist, turquoise alpine lake, and frosted snow peaks.
    GlacialLakeMist,
    /// Warm amber-coral dusk sky with blazing alpenglow mountain ridges.
    SunsetDolomites,
    /// Cobalt twilight sky with subtle emerald aurora shimmer over dark spruce silhouettes.
    NorthernTwilight,
}

impl ScenicBackdropPreset {
    /// All four scenic presets in display order.
    pub const ALL: [Self; 4] = [
        Self::AlpinePineRidge,
        Self::GlacialLakeMist,
        Self::SunsetDolomites,
        Self::NorthernTwilight,
    ];

    /// Short human-readable label for preset chips and captions.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::AlpinePineRidge => "Alpine Ridge",
            Self::GlacialLakeMist => "Glacial Mist",
            Self::SunsetDolomites => "Dolomites",
            Self::NorthernTwilight => "Twilight",
        }
    }

    /// Descriptive shot title shown in the right obsidian project stage.
    #[must_use]
    pub const fn shot_title(self) -> &'static str {
        match self {
            Self::AlpinePineRidge => "01 · Alpine Pine Ridge",
            Self::GlacialLakeMist => "02 · Glacial Lake Mist",
            Self::SunsetDolomites => "03 · Sunset Dolomites",
            Self::NorthernTwilight => "04 · Northern Twilight",
        }
    }

    /// Resolves a preset from a zero-based index, clamping out-of-range values to the first preset.
    #[must_use]
    pub const fn from_index(index: usize) -> Self {
        match index {
            1 => Self::GlacialLakeMist,
            2 => Self::SunsetDolomites,
            3 => Self::NorthernTwilight,
            _ => Self::AlpinePineRidge,
        }
    }

    /// Returns the zero-based preset index (`0..=3`).
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::AlpinePineRidge => 0,
            Self::GlacialLakeMist => 1,
            Self::SunsetDolomites => 2,
            Self::NorthernTwilight => 3,
        }
    }
}

#[derive(Clone, Copy)]
struct LandscapeTheme {
    sky_top: [f64; 3],
    sky_horizon: [f64; 3],
    sun_glow: [f64; 3],
    sun_pos: (f64, f64),
    far_peak: [f64; 3],
    ridge_lit: [f64; 3],
    ridge_shadow: [f64; 3],
    pine_far: [f64; 3],
    pine_near: [f64; 3],
    lake_tint: [f64; 3],
    seed: f64,
}

fn theme_for(preset: ScenicBackdropPreset) -> LandscapeTheme {
    match preset {
        ScenicBackdropPreset::AlpinePineRidge => LandscapeTheme {
            sky_top: [0.56, 0.74, 0.92],
            sky_horizon: [0.97, 0.92, 0.80],
            sun_glow: [1.0, 0.94, 0.76],
            sun_pos: (0.28, 0.22),
            far_peak: [0.52, 0.62, 0.74],
            ridge_lit: [0.95, 0.74, 0.44],
            ridge_shadow: [0.22, 0.30, 0.40],
            pine_far: [0.09, 0.22, 0.18],
            pine_near: [0.04, 0.13, 0.11],
            lake_tint: [0.10, 0.26, 0.30],
            seed: 0.0,
        },
        ScenicBackdropPreset::GlacialLakeMist => LandscapeTheme {
            sky_top: [0.44, 0.68, 0.88],
            sky_horizon: [0.88, 0.95, 0.98],
            sun_glow: [0.95, 0.99, 1.0],
            sun_pos: (0.34, 0.18),
            far_peak: [0.64, 0.78, 0.86],
            ridge_lit: [0.88, 0.94, 0.98],
            ridge_shadow: [0.28, 0.44, 0.56],
            pine_far: [0.11, 0.27, 0.28],
            pine_near: [0.05, 0.16, 0.18],
            lake_tint: [0.14, 0.46, 0.54],
            seed: 11.4,
        },
        ScenicBackdropPreset::SunsetDolomites => LandscapeTheme {
            sky_top: [0.26, 0.30, 0.54],
            sky_horizon: [0.99, 0.62, 0.40],
            sun_glow: [1.0, 0.78, 0.48],
            sun_pos: (0.24, 0.30),
            far_peak: [0.46, 0.34, 0.48],
            ridge_lit: [0.98, 0.52, 0.32],
            ridge_shadow: [0.20, 0.14, 0.28],
            pine_far: [0.12, 0.11, 0.18],
            pine_near: [0.05, 0.06, 0.10],
            lake_tint: [0.28, 0.18, 0.26],
            seed: 23.7,
        },
        ScenicBackdropPreset::NorthernTwilight => LandscapeTheme {
            sky_top: [0.08, 0.14, 0.32],
            sky_horizon: [0.24, 0.68, 0.64],
            sun_glow: [0.32, 0.92, 0.72],
            sun_pos: (0.30, 0.24),
            far_peak: [0.18, 0.32, 0.46],
            ridge_lit: [0.56, 0.82, 0.84],
            ridge_shadow: [0.09, 0.14, 0.26],
            pine_far: [0.05, 0.14, 0.18],
            pine_near: [0.02, 0.07, 0.10],
            lake_tint: [0.06, 0.20, 0.28],
            seed: 37.2,
        },
    }
}

/// Deterministically rasterizes a high-dynamic-range scenic alpine landscape into an [`RgbaImage`].
///
/// `pan_x` and `pan_y` (typically in `-1.0..=1.0`) shift the camera horizontally and vertically so
/// panning the wallpaper behind a blurred glass panel refracts sky, sunlit rock, and dark pines in
/// real time.
#[must_use]
pub fn render_scenic_backdrop(
    preset: ScenicBackdropPreset,
    size: PixelSize,
    pan_x: f64,
    pan_y: f64,
) -> RgbaImage {
    if size.width == 0 || size.height == 0 {
        return RgbaImage::external_texture_placeholder().clone();
    }
    let Some(byte_len) = (size.width as usize)
        .checked_mul(size.height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
    else {
        return RgbaImage::external_texture_placeholder().clone();
    };

    let theme = theme_for(preset);
    let px_shift = if pan_x.is_finite() {
        pan_x.clamp(-1.5, 1.5) * 0.45
    } else {
        0.0
    };
    let py_shift = if pan_y.is_finite() {
        pan_y.clamp(-1.0, 1.0) * 0.12
    } else {
        0.0
    };

    let w = f64::from(size.width);
    let h = f64::from(size.height);
    let mut pixels = vec![0u8; byte_len];

    for py in 0..size.height {
        let v = ((f64::from(py) + 0.5) / h + py_shift).clamp(0.0, 1.0);
        for px in 0..size.width {
            let u = (f64::from(px) + 0.5) / w + px_shift;
            let rgb = sample_landscape(u, v, theme);
            let idx = ((py as usize) * (size.width as usize) + (px as usize)) * 4;
            pixels[idx] = to_u8(rgb[0]);
            pixels[idx + 1] = to_u8(rgb[1]);
            pixels[idx + 2] = to_u8(rgb[2]);
            pixels[idx + 3] = 255;
        }
    }

    RgbaImage::new(size, pixels)
        .unwrap_or_else(|_| RgbaImage::external_texture_placeholder().clone())
}

fn sample_landscape(u: f64, v: f64, t: LandscapeTheme) -> [f64; 3] {
    let lake_line = 0.77;
    if v >= lake_line {
        return sample_lake(u, v, lake_line, t);
    }
    sample_above_lake(u, v, t)
}

fn sample_above_lake(u: f64, v: f64, t: LandscapeTheme) -> [f64; 3] {
    let mut col = sample_sky(u, v, t);

    let far_h = far_mountain_height(u, t.seed);
    if v >= far_h {
        let haze = ((v - far_h) * 3.2).clamp(0.0, 1.0);
        col = mix3(t.far_peak, t.sky_horizon, 0.34 - haze * 0.16);
    }

    let ridge_h = sunlit_ridge_height(u, t.seed);
    if v >= ridge_h {
        let slope = (sunlit_ridge_height(u + 0.008, t.seed) - ridge_h) * 65.0;
        let sun_fac = (0.52 - slope * 0.55).clamp(0.0, 1.0);
        let snow = ((0.44 - v) * 6.5).clamp(0.0, 0.55);
        let rock = mix3(t.ridge_shadow, t.ridge_lit, sun_fac);
        col = mix3(rock, t.sun_glow, snow * 0.6);
        let mist = ((v - 0.56) * 3.4).clamp(0.0, 0.28);
        col = mix3(col, t.sky_horizon, mist);
    }

    let far_pine = pine_canopy_height(u * 1.45 + 0.2, 0.61, 0.085, t.seed + 3.1);
    if v >= far_pine {
        let depth = ((v - far_pine) * 4.0).clamp(0.0, 1.0);
        col = mix3(t.pine_far, t.pine_near, depth * 0.55);
    }

    let near_pine = pine_canopy_height(u * 2.15 + 0.7, 0.68, 0.105, t.seed + 7.9);
    if v >= near_pine {
        let shade = 0.75 + 0.25 * noise1(u * 28.0 + t.seed);
        col = scale3(t.pine_near, shade);
    }
    col
}

fn sample_sky(u: f64, v: f64, t: LandscapeTheme) -> [f64; 3] {
    let grad = (v / 0.58).clamp(0.0, 1.0).powf(1.25);
    let mut sky = mix3(t.sky_top, t.sky_horizon, grad);

    let dx = (u - t.sun_pos.0) * 1.35;
    let dy = v - t.sun_pos.1;
    let glow = (-(dx * dx + dy * dy) * 7.5).exp();
    sky = mix3(sky, t.sun_glow, (glow * 0.62).clamp(0.0, 0.75));

    let cloud_band = fbm2(u * 3.6 + t.seed * 0.1, v * 11.0);
    let cloud_mask = ((cloud_band - 0.52) * 3.4).clamp(0.0, 1.0) * (1.0 - grad * 0.65);
    mix3(sky, t.sun_glow, cloud_mask * 0.32)
}

fn sample_lake(u: f64, v: f64, lake_line: f64, t: LandscapeTheme) -> [f64; 3] {
    let depth = ((v - lake_line) / (1.0 - lake_line)).clamp(0.0, 1.0);
    let ripple = ((v * 110.0 + noise1(u * 18.0 + t.seed) * 4.0).sin()) * (0.004 + depth * 0.012);
    let refl_v = (lake_line - (v - lake_line) * 1.15).clamp(0.06, lake_line - 0.01);
    let reflected = sample_above_lake(u + ripple, refl_v, t);
    let shimmer = (0.5 + 0.5 * (u * 22.0 + v * 90.0).sin()) * 0.08 * (1.0 - depth * 0.5);
    let water = mix3(reflected, t.lake_tint, 0.36 + depth * 0.28);
    mix3(water, t.sun_glow, shimmer)
}

fn far_mountain_height(u: f64, seed: f64) -> f64 {
    let n1 = noise1(u * 2.6 + seed);
    let n2 = noise1(u * 6.2 + seed * 1.7) * 0.42;
    let n3 = noise1(u * 13.5 + seed * 2.3) * 0.16;
    0.43 - (n1 + n2 + n3) * 0.13
}

fn sunlit_ridge_height(u: f64, seed: f64) -> f64 {
    let broad = (u * 3.4 + seed * 0.4).sin() * 0.055;
    let crag = (noise1(u * 5.4 + seed + 2.1) - 0.5).abs() * 0.16;
    let detail = noise1(u * 15.0 + seed + 5.7) * 0.032;
    0.53 - crag - detail + broad
}

fn pine_canopy_height(x: f64, base_y: f64, amp: f64, seed: f64) -> f64 {
    let cluster = noise1(x * 3.2 + seed) * amp;
    let cell = (x * 16.0 + seed).fract();
    let tree_id = (x * 16.0 + seed).floor();
    let tree_h = (0.45 + 0.55 * hash1(tree_id + seed * 3.7)) * (amp * 0.82);
    let spire = (1.0 - (cell - 0.5).abs() * 2.0).max(0.0);
    let needle_jag = (spire * 5.0).fract() * 0.008;
    base_y - cluster * 0.55 - spire * tree_h - needle_jag
}

fn hash1(n: f64) -> f64 {
    (n.sin() * 43_758.545_312_3).fract().abs()
}

fn noise1(x: f64) -> f64 {
    let i = x.floor();
    let f = x - i;
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash1(i * 127.1 + 31.7);
    let b = hash1((i + 1.0) * 127.1 + 31.7);
    a + (b - a) * u
}

fn hash2(x: f64, y: f64) -> f64 {
    ((x * 127.1 + y * 311.7).sin() * 43_758.545_312_3)
        .fract()
        .abs()
}

fn value_noise2(x: f64, y: f64) -> f64 {
    let ix = x.floor();
    let iy = y.floor();
    let fx = x - ix;
    let fy = y - iy;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash2(ix, iy);
    let b = hash2(ix + 1.0, iy);
    let c = hash2(ix, iy + 1.0);
    let d = hash2(ix + 1.0, iy + 1.0);
    let top = a + (b - a) * ux;
    let bot = c + (d - c) * ux;
    top + (bot - top) * uy
}

fn fbm2(mut x: f64, mut y: f64) -> f64 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    for _ in 0..3 {
        sum += amp * value_noise2(x, y);
        x = x * 2.04 + 9.3;
        y = y * 2.04 + 4.7;
        amp *= 0.5;
    }
    sum
}

fn mix3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    let k = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
    ]
}

fn scale3(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn to_u8(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}
