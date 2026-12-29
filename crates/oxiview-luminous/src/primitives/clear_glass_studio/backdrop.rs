//! Procedural panoramic alpine wallpaper renderer for [`super::ClearGlassStudio`].
//!
//! Deterministically synthesizes multi-tonal landscapes (bright cream-blue sky,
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
    /// Returns the localized short label for preset controls.
    #[must_use]
    pub const fn localized_label(self, lang: crate::LuminousLanguage) -> &'static str {
        lang.text(
            self.label(),
            match self {
                Self::AlpinePineRidge => "高山松岭",
                Self::GlacialLakeMist => "冰湖薄雾",
                Self::SunsetDolomites => "多洛米蒂",
                Self::NorthernTwilight => "北境暮光",
            },
        )
    }

    /// Returns the localized shot number and scenic title.
    #[must_use]
    pub const fn localized_shot_title(self, lang: crate::LuminousLanguage) -> &'static str {
        lang.text(
            self.shot_title(),
            match self {
                Self::AlpinePineRidge => "01 · 高山松岭",
                Self::GlacialLakeMist => "02 · 冰湖薄雾",
                Self::SunsetDolomites => "03 · 多洛米蒂日落",
                Self::NorthernTwilight => "04 · 北境暮光",
            },
        )
    }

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
            sun_pos: (0.22, 0.18),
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

/// Rasterizes a scenic panorama into straight sRGB at the supplied physical pixel size.
/// The camera uses a common world scale on both axes. A wider viewport exposes more
/// terrain instead of stretching the peaks. Pan offsets are fractions in -1..=1.
#[must_use]
pub fn render_scenic_backdrop(
    preset: ScenicBackdropPreset,
    size: PixelSize,
    pan_x: f64,
    pan_y: f64,
) -> RgbaImage {
    let Some(mut raster) = ScenicRaster::new(preset, size, pan_x, pan_y) else {
        return RgbaImage::external_texture_placeholder().clone();
    };
    raster.advance(usize::MAX);
    raster.finish()
}

// Keep the original scanline order. Reflections read earlier rows and the
// grain sequence must not restart at a frame boundary.
pub(super) struct ScenicRaster {
    size: PixelSize,
    theme: LandscapeTheme,
    columns: Vec<Ridge>,
    y0: f64,
    pixels: Vec<u8>,
    seed: u32,
    next_row: usize,
}

impl ScenicRaster {
    pub(super) fn new(
        preset: ScenicBackdropPreset,
        size: PixelSize,
        pan_x: f64,
        pan_y: f64,
    ) -> Option<Self> {
        let (width, height) = (size.width as usize, size.height as usize);
        let count = width
            .checked_mul(height)
            .filter(|n| (1..=32_000_000).contains(n))?;
        let theme = theme_for(preset);
        let shift = |a: f64| {
            if a.is_finite() {
                a.clamp(-1.0, 1.0)
            } else {
                0.0
            }
        };
        let x0 = 0.5 + 0.32 * shift(pan_x) - 0.25 * width as f64 / height as f64;
        let y0 = 0.09 * shift(pan_y);
        let dx = 0.5 / height as f64;
        let columns: Vec<_> = (0..width)
            .map(|i| Ridge::new(x0 + (i as f64 + 0.5) * dx, theme))
            .collect();
        Some(Self {
            size,
            theme,
            columns,
            y0,
            pixels: vec![0; count * 4],
            seed: 7,
            next_row: 0,
        })
    }

    pub(super) fn advance(&mut self, pixel_budget: usize) -> bool {
        let (width, height) = (self.size.width as usize, self.size.height as usize);
        let end = self
            .next_row
            .saturating_add((pixel_budget / width).max(1))
            .min(height);
        let pixels = &mut self.pixels;
        let theme = &self.theme;
        let y0 = self.y0;
        for py in self.next_row..end {
            let y = (py as f64 + 0.5) / height as f64 + y0;
            let row = py * width * 4;
            let sky = mix(theme.sky_top, theme.sky_horizon, (y / 0.60).clamp(0.0, 1.0));
            let shimmer = (y * 340.0).sin() * 0.005 + (y * 197.0).cos() * 0.002;
            for (px, col) in self.columns.iter().enumerate() {
                self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let grain = f64::from(self.seed >> 24) / 255.0 - 0.5;
                let idx = row + px * 4;
                let rgb = if y < WATER_LINE {
                    col.color(y, theme, sky, grain)
                } else {
                    let reflect =
                        (WATER_LINE - (y - WATER_LINE) * 1.25 - y0 + shimmer + grain * 0.02)
                            .clamp(0.0, 1.0);
                    let src = ((reflect * height as f64) as usize).min(py.saturating_sub(1));
                    let p = (src * width + px) * 4;
                    let reflected =
                        [pixels[p], pixels[p + 1], pixels[p + 2]].map(|v| f64::from(v) / 255.0);
                    let depth = (y - WATER_LINE) * 2.0;
                    let glow = (0.11 + shimmer * 6.0) * col.glare;
                    mix(
                        mix(reflected, theme.lake_tint, 0.26 + depth * 0.72),
                        theme.sun_glow,
                        glow,
                    )
                };
                for (k, value) in rgb.into_iter().enumerate() {
                    pixels[idx + k] = (value * 255.0 + grain * 2.8 + 0.5) as u8;
                }
                pixels[idx + 3] = 255;
            }
        }
        self.next_row = end;
        end == height
    }

    pub(super) fn finish(self) -> RgbaImage {
        RgbaImage::new(self.size, self.pixels)
            .unwrap_or_else(|_| RgbaImage::external_texture_placeholder().clone())
    }
}

const WATER_LINE: f64 = 0.74;
type Rgb = [f64; 3];

// The silhouette and long shadows depend only on the horizontal coordinate.
// Sample high-frequency ridges once per column, even at double display scale.
struct Ridge {
    x: f64,
    distant: f64,
    peak: f64,
    slope: f64,
    foothill: f64,
    trees: f64,
    near: f64,
    bark: Rgb,
    glare: f64,
    vapor: f64,
}

impl Ridge {
    fn new(x: f64, t: LandscapeTheme) -> Self {
        let u = x + t.seed;
        let peak = ridge(u);
        let slope = (ridge(u + 0.025) - ridge(u - 0.025)) * 11.0;
        let uneven = noise(u * 185.0) - 0.5;
        let foothill = 0.726 - 0.26 * terrain(u * 0.41 + 12.7) - 0.045 * terrain(u * 2.0);
        let trees = 0.780
            - 0.24 * terrain(u * 0.32 + 7.7)
            - 0.052 * terrain(u + 9.0)
            - tree_height(u, 200.0) * (0.002 + 0.026 * terrain(u + 2.3));
        let near = 0.936
            - 0.311 * terrain(u * 0.72 + 2.0)
            - 0.053 * terrain(u + 6.4)
            - tree_height(u + 4.3, 79.0) * (0.016 + 0.151 * noise(u * 8.2 + 0.6));
        let dx = x - t.sun_pos.0;
        Self {
            x,
            peak,
            distant: 0.51 - 0.28 * terrain(u * 0.78 + 8.2),
            slope,
            foothill,
            trees,
            near,
            bark: t.pine_near.map(|v| v * (0.92 + 0.25 * uneven)),
            glare: (-dx * dx * 24.0).exp(),
            vapor: terrain(u * 0.7 + 18.7) * 0.06,
        }
    }

    fn color(&self, y: f64, t: &LandscapeTheme, sky: Rgb, grain: f64) -> Rgb {
        if y >= self.near {
            return self.bark;
        }
        if y >= self.trees {
            return mix(t.pine_far, t.far_peak, (y - self.trees) * 0.88);
        }
        if y >= self.foothill {
            return mix(
                t.ridge_shadow,
                t.sky_horizon,
                (y - self.foothill) * 1.5 + 0.08,
            );
        }
        if y >= self.peak {
            return mountainside(self.x + t.seed, y, self.slope, grain, t);
        }
        if y >= self.distant {
            return mix(t.far_peak, t.sky_horizon, 0.18 + (y - self.distant) * 1.8);
        }
        let dy = y - t.sun_pos.1;
        let disc = (self.x - t.sun_pos.0).powi(2) * 4.0 + dy * dy;
        let halo = self.glare / (1.0 + dy * dy * 18.0);
        let cloud_y = (y - self.vapor + (self.x - 0.5) * 0.084) * 32.0;
        let cirrus = (1.0 - (cloud_y - 4.0).abs()).max(0.0) * (self.vapor * 4.0);
        let glow = (halo * 0.68 + cirrus + (1.0 - disc * 1050.0).max(0.0)).min(1.0);
        mix(sky, t.sun_glow, glow)
    }
}

fn ridge(u: f64) -> f64 {
    // Different frequencies define the large summits, shoulders and shattered skyline.
    let crest = 1.0 - (noise(u * 3.2 + 2.7) - 0.5).abs() * 2.0;
    0.65 - terrain(u * 0.76) * 0.43 - terrain(u * 2.7) * 0.145 - crest * 0.072
        + 0.072 * (u * 7.2 - 0.6).cos()
}

fn mountainside(u: f64, y: f64, slope: f64, grain: f64, t: &LandscapeTheme) -> Rgb {
    // Oblique fracture planes fan away from the crest. Perturbing both axes
    // avoids repeating a column's lighting down the entire face of the rock.
    let warp = field(u * 14.0, y * 9.0) * 0.065;
    let x = u + warp + y * 0.31;
    let block = field(x * 27.0, y * 9.0);
    let spur = field((u - y * 0.28) * 75.0, (y + u * 1.5) * 21.0);
    let chips = field((x + spur * 0.013) * 170.0, (y - u) * 99.0);
    let tilt = slope * 0.45 + (block - 0.5) * 1.2 + (spur - 0.5) * 0.68 + (chips - 0.5) * 0.34;
    let sun = ((tilt - 0.12) * 4.0).clamp(0.0, 1.0);
    let snow_line = (0.43 - y) * 6.3 + (chips - 0.64) * 1.5 + (spur - 0.50) * 1.35 + 0.11 * grain;
    let snow = (snow_line * 5.0).clamp(0.0, 1.0);
    let stone = mix(t.ridge_shadow, t.ridge_lit, sun * 0.51 + 0.03);
    let ice = mix(t.far_peak, t.sun_glow, sun * 0.74 + 0.23);
    let rock = mix(stone, ice, snow);
    mix(
        rock,
        t.sky_horizon,
        ((y - 0.31) * 1.64 + 0.12 * grain).clamp(0.0, 0.48),
    )
}

fn field(x: f64, y: f64) -> f64 {
    let j = y.floor();
    let t = y - j;
    noise(x + 113.0 * j) * (1.0 - t) + noise(x + 113.0 * (j + 1.0)) * t
}

fn terrain(u: f64) -> f64 {
    let mut sum = 0.0;
    let mut amp = 0.50;
    let mut x = u * 5.1;
    for _ in 0..8 {
        sum += noise(x) * amp;
        x = x * 2.04 + 7.8;
        amp *= 0.56;
    }
    sum
}

fn tree_height(x: f64, density: f64) -> f64 {
    let cell = x * density;
    let i = cell.floor();
    let offset = cell - i - 0.35 - hash(i) * 0.3;
    let height = 0.08 + 0.92 * hash(i + 53.0);
    let branches = 0.21 * noise(cell * 52.0);
    height * (1.0 - offset.abs() * 2.35 - branches).max(0.0)
}

fn hash(i: f64) -> f64 {
    let mut n = (i as i64 as u32).wrapping_mul(0x7feb352d);
    n ^= n >> 16;
    n = n.wrapping_mul(0x846ca68b);
    f64::from(n ^ (n >> 16)) / f64::from(u32::MAX)
}

fn noise(x: f64) -> f64 {
    let i = x.floor();
    let f = x - i;
    hash(i) * (1.0 - f) + hash(i + 1.0) * f
}

fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let k = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
    ]
}
