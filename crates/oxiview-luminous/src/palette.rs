//! Dual-appearance color tokens, typography roles, spring presets, and Aurora light field.

use crate::oklch::{oklch_to_srgb, with_alpha};
use oxiview_base::{Color, PixelSize, RgbaImage};
use oxiview_style::motion::Spring;
use oxiview_text::TextStyle;

/// Default OKLCH accent hue in degrees (iris `#6E7BF2` / `#4F5DE0`).
pub const DEFAULT_ACCENT_HUE_DEG: f64 = 238.0;

/// Minimum supported OKLCH accent hue in degrees.
pub const MIN_ACCENT_HUE_DEG: f64 = 175.0;

/// Maximum supported OKLCH accent hue in degrees.
pub const MAX_ACCENT_HUE_DEG: f64 = 320.0;

/// Primary sans-serif font stack for Luminous Precision interface copy.
pub const SANS_FONT_STACK: &str = "Inter, Luminous CJK, Helvetica Neue, system-ui, PingFang SC, Noto Sans SC, Microsoft YaHei, Hiragino Sans GB, Noto Sans";

/// Primary monospace font stack for metrics, shader identifiers, and keycaps.
pub const MONO_FONT_STACK: &str =
    "JetBrains Mono, SF Mono, Menlo, Cascadia Code, monospace, Luminous CJK, Inter, Noto Sans";

/// Appearance mode for Luminous Precision surfaces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LuminousAppearance {
    /// Deep obsidian dark surface theme.
    #[default]
    ObsidianDark,
    /// High-clarity porcelain light surface theme.
    PorcelainLight,
}

/// Complete 28-role optical color palette for Luminous Precision.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct LuminousPalette {
    /// Active appearance mode.
    pub appearance: LuminousAppearance,
    /// Active OKLCH accent hue in degrees.
    pub accent_hue_deg: f64,
    /// Window shell and outermost backdrop.
    pub canvas: Color,
    /// Primary workbench stage and hero shell.
    pub base: Color,
    /// Cards, panels, and elevated controls.
    pub plate: Color,
    /// Recessed tracks, chart stages, and input wells.
    pub well: Color,
    /// Pitch-dark high-DR active capsule and comet card interior.
    pub obsidian_core: Color,
    /// Frosted modal, dock, and HUD backdrop fill.
    pub glass_fill: Color,
    /// Quiet 1-point resting hairline.
    pub border_hairline: Color,
    /// Focused containers, keycaps, and dividers.
    pub border_strong: Color,
    /// 1-point top inset specular bevel highlight.
    pub catchlight: Color,
    /// Technical dot-matrix backdrop markers.
    pub grid_dot: Color,
    /// Headings, active labels, and primary metrics.
    pub text_primary: Color,
    /// Descriptions, inactive tabs, and metadata.
    pub text_secondary: Color,
    /// Placeholders, captions, and axis labels.
    pub text_muted: Color,
    /// Monochrome porcelain/ink primary action fill.
    pub cta_bg: Color,
    /// Label on monochrome primary action.
    pub cta_fg: Color,
    /// Primary optical accent (OKLCH hue-driven, default 238 deg).
    pub iris: Color,
    /// Secondary chromatic dispersion and telemetry highlight.
    pub cyan: Color,
    /// Leading white-hot needle core of comet trails and specular arcs.
    pub incandescent: Color,
    /// Exponential trailing tail of constant-arc-length comets.
    pub indigo_tail: Color,
    /// Verified state, healthy status dot, and output bus pulses.
    pub emerald: Color,
    /// 120 Hz frame-budget threshold (8.33 ms) and warnings.
    pub amber: Color,
    /// Validation errors and destructive actions.
    pub rose: Color,
    /// Inline error surface.
    pub error_bg: Color,
    /// 2-point keyboard focus ring.
    pub focus_halo: Color,
    /// Translucent modal backdrop scrim.
    pub scrim: Color,
    /// Floating optical scrollbar thumb at rest.
    pub scrollbar_idle: Color,
    /// Floating optical scrollbar thumb on pointer hover.
    pub scrollbar_hover: Color,
    /// Floating optical scrollbar thumb while dragging.
    pub scrollbar_active: Color,
}

impl Default for LuminousPalette {
    fn default() -> Self {
        Self::for_appearance(LuminousAppearance::ObsidianDark, DEFAULT_ACCENT_HUE_DEG)
    }
}

impl LuminousPalette {
    /// Resolves the 28-role palette for `appearance` and an OKLCH accent hue (`175..=320` deg).
    pub fn for_appearance(appearance: LuminousAppearance, accent_hue_deg: f64) -> Self {
        let hue = if accent_hue_deg.is_finite() {
            accent_hue_deg.clamp(MIN_ACCENT_HUE_DEG, MAX_ACCENT_HUE_DEG)
        } else {
            DEFAULT_ACCENT_HUE_DEG
        };
        // Rotate around the measured OKLCH coordinates of each specified iris swatch.
        let rotation = hue - DEFAULT_ACCENT_HUE_DEG;
        match appearance {
            LuminousAppearance::ObsidianDark => {
                let iris = oklch_to_srgb(0.631_434, 0.176_447, 275.452 + rotation, 1.0);
                Self {
                    appearance,
                    accent_hue_deg: hue,
                    canvas: rgb(0x09, 0x0A, 0x0D),
                    base: rgb(0x0D, 0x0F, 0x14),
                    plate: rgb(0x12, 0x15, 0x1D),
                    well: rgb(0x08, 0x09, 0x0D),
                    obsidian_core: rgb(0x0A, 0x0C, 0x12),
                    glass_fill: rgba(0x10, 0x13, 0x1B, 0xCC),
                    border_hairline: rgba(0x68, 0x71, 0x80, 0x14),
                    border_strong: rgba(0x77, 0x7D, 0x8D, 0x29),
                    catchlight: rgba(0x6A, 0x75, 0x85, 0x24),
                    grid_dot: rgba(0x64, 0x6D, 0x80, 0x17),
                    text_primary: rgb(0xF3, 0xF4, 0xF6),
                    text_secondary: rgb(0x9C, 0xA3, 0xAF),
                    text_muted: rgb(0x6B, 0x72, 0x80),
                    cta_bg: rgb(0xF3, 0xF4, 0xF6),
                    cta_fg: rgb(0x09, 0x0A, 0x0D),
                    iris,
                    cyan: rgb(0x22, 0xD3, 0xEE),
                    incandescent: rgb(0xF8, 0xFA, 0xFC),
                    indigo_tail: rgb(0x63, 0x66, 0xF1),
                    emerald: rgb(0x10, 0xB9, 0x81),
                    amber: rgb(0xF5, 0x9E, 0x0B),
                    rose: rgb(0xF8, 0x71, 0x71),
                    error_bg: rgb(0x3B, 0x15, 0x19),
                    focus_halo: with_alpha(iris, f32::from(0x6Bu8) / 255.0),
                    scrim: rgba(0x05, 0x06, 0x0A, 0x9E),
                    scrollbar_idle: rgba(0x94, 0xA3, 0xB8, 0x38),
                    scrollbar_hover: with_alpha(iris, f32::from(0x94u8) / 255.0),
                    scrollbar_active: rgba(0x22, 0xD3, 0xEE, 0xCC),
                }
            }
            LuminousAppearance::PorcelainLight => {
                let iris = oklch_to_srgb(0.543_780, 0.197_598, 273.253 + rotation, 1.0);
                Self {
                    appearance,
                    accent_hue_deg: hue,
                    canvas: rgb(0xF4, 0xF6, 0xFA),
                    base: rgb(0xFA, 0xFB, 0xFD),
                    plate: rgb(0xFF, 0xFF, 0xFF),
                    well: rgb(0xEC, 0xF0, 0xF7),
                    obsidian_core: rgb(0xFF, 0xFF, 0xFF),
                    glass_fill: rgba(0xFF, 0xFF, 0xFF, 0xDB),
                    border_hairline: rgba(0x0F, 0x17, 0x2A, 0x17),
                    border_strong: rgba(0x0F, 0x17, 0x2A, 0x2E),
                    catchlight: rgba(0xFF, 0xFF, 0xFF, 0xF2),
                    grid_dot: rgba(0x0F, 0x17, 0x2A, 0x17),
                    text_primary: rgb(0x11, 0x13, 0x18),
                    text_secondary: rgb(0x4B, 0x55, 0x63),
                    text_muted: rgb(0x6B, 0x72, 0x80),
                    cta_bg: rgb(0x11, 0x13, 0x18),
                    cta_fg: rgb(0xFF, 0xFF, 0xFF),
                    iris,
                    cyan: rgb(0x08, 0x91, 0xB2),
                    incandescent: rgb(0xFF, 0xFF, 0xFF),
                    indigo_tail: rgb(0x43, 0x38, 0xCA),
                    emerald: rgb(0x05, 0x96, 0x69),
                    amber: rgb(0xD9, 0x77, 0x06),
                    rose: rgb(0xDC, 0x26, 0x26),
                    error_bg: rgb(0xFE, 0xE2, 0xE2),
                    focus_halo: with_alpha(iris, f32::from(0x6Bu8) / 255.0),
                    scrim: rgba(0x0F, 0x17, 0x2A, 0x4D),
                    scrollbar_idle: rgba(0x47, 0x55, 0x69, 0x38),
                    scrollbar_hover: with_alpha(iris, f32::from(0x8Cu8) / 255.0),
                    scrollbar_active: rgba(0x08, 0x91, 0xB2, 0xCC),
                }
            }
        }
    }
}

/// Typographic scale roles defined by Luminous Precision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LuminousTypeRole {
    /// 34/39pt bold, -0.85pt tracking.
    HeroDisplay,
    /// 22/28pt bold, -0.45pt tracking.
    SectionTitle,
    /// 23/28pt semibold tabular monospace.
    OdometerDigit,
    /// 14/20pt semibold, -0.15pt tracking.
    CardTitle,
    /// 13/20pt regular.
    Body,
    /// 12/16pt medium.
    ControlLabel,
    /// 11/16pt medium tabular monospace, +0.1pt tracking.
    MonoMeta,
    /// 10/14pt medium monospace.
    Keycap,
}

/// Builds a [`TextStyle`] for a Luminous Precision typography role and color.
pub fn luminous_text_style(role: LuminousTypeRole, color: Color) -> TextStyle {
    let (size, line_height, weight, tracking, family, tabular) = match role {
        LuminousTypeRole::HeroDisplay => (34.0, 39.0, 700, -0.85, SANS_FONT_STACK, false),
        LuminousTypeRole::SectionTitle => (22.0, 28.0, 700, -0.45, SANS_FONT_STACK, false),
        LuminousTypeRole::OdometerDigit => (23.0, 28.0, 600, 0.0, MONO_FONT_STACK, true),
        LuminousTypeRole::CardTitle => (14.0, 20.0, 600, -0.15, SANS_FONT_STACK, false),
        LuminousTypeRole::Body => (13.0, 20.0, 400, 0.0, SANS_FONT_STACK, false),
        LuminousTypeRole::ControlLabel => (12.0, 16.0, 500, 0.0, SANS_FONT_STACK, false),
        LuminousTypeRole::MonoMeta => (11.0, 16.0, 500, 0.1, MONO_FONT_STACK, true),
        LuminousTypeRole::Keycap => (10.0, 14.0, 500, 0.0, MONO_FONT_STACK, true),
    };
    TextStyle {
        font_size: size,
        color,
        family: Some(family.to_owned()),
        weight,
        line_height: line_height / size,
        tracking,
        tabular_nums: tabular,
        ..TextStyle::default()
    }
}

/// Analytical damped spring presets tuned for Luminous Precision physics.
pub struct LuminousSprings;

impl LuminousSprings {
    /// Sliding segmented capsule and command row glide (`m=0.35, k=320, c=24`).
    pub const SEGMENTED_PILL: Spring = Spring {
        mass: 0.35,
        stiffness: 320.0,
        damping: 24.0,
        position_epsilon: 0.05,
        velocity_epsilon: 0.05,
    };

    /// Shared card geometry handoff to the inspector.
    pub const CARD_MORPH: Spring = Spring {
        mass: 0.35,
        stiffness: 300.,
        damping: 26.,
        position_epsilon: 0.05,
        velocity_epsilon: 0.10,
    };

    /// Container width/height morphing without glyph distortion (`m=0.32, k=310, c=24`).
    pub const DYNAMIC_ISLAND: Spring = Spring {
        mass: 0.32,
        stiffness: 310.0,
        damping: 24.0,
        position_epsilon: 0.10,
        velocity_epsilon: 0.10,
    };

    /// Floating Optical Dock Gaussian magnification (`m=0.14, k=200, c=14`).
    pub const DOCK_WAVE: Spring = Spring {
        mass: 0.14,
        stiffness: 200.0,
        damping: 14.0,
        position_epsilon: 0.001,
        velocity_epsilon: 0.001,
    };

    /// Card 2D affine parallax and multi-plane depth shift (`m=0.50, k=220, c=20`).
    pub const PARALLAX_TILT: Spring = Spring {
        mass: 0.50,
        stiffness: 220.0,
        damping: 20.0,
        position_epsilon: 0.001,
        velocity_epsilon: 0.001,
    };

    /// 2.5x OpticalLoupe pointer chase (`m=0.25, k=320, c=24`).
    pub const LOUPE_FOLLOW: Spring = Spring {
        mass: 0.25,
        stiffness: 320.0,
        damping: 24.0,
        position_epsilon: 0.05,
        velocity_epsilon: 0.05,
    };
}

/// Parameters controlling the hero OKLCH 4-octave FBM Aurora optical light field.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct AuroraLightFieldSpec {
    /// Monotonic animation time in seconds.
    pub time_secs: f64,
    /// Normalized pointer coordinates `(mx, my)` in `0.0..=1.0`.
    pub pointer: (f64, f64),
    /// OKLCH accent hue in degrees (`175.0..=320.0`).
    pub accent_hue_deg: f64,
    /// Target appearance mode.
    pub appearance: LuminousAppearance,
}

impl Default for AuroraLightFieldSpec {
    fn default() -> Self {
        Self {
            time_secs: 0.0,
            pointer: (0.5, 0.5),
            accent_hue_deg: DEFAULT_ACCENT_HUE_DEG,
            appearance: LuminousAppearance::ObsidianDark,
        }
    }
}

/// Complete WGSL vertex and fragment shader for the 4-octave FBM + spring-cursor OKLCH
/// Aurora light field consumed by `wgpu` applications.
pub const AURORA_LIGHT_FIELD_WGSL: &str = include_str!("aurora.wgsl");

/// Deterministically rasterizes the 4-octave FBM OKLCH Aurora light field on the CPU
/// for `oxiview-render-cpu` snapshots and non-GPU environments.
#[must_use]
pub fn render_aurora_cpu(spec: AuroraLightFieldSpec, size: PixelSize) -> RgbaImage {
    if size.width == 0 || size.height == 0 {
        return RgbaImage::external_texture_placeholder().clone();
    }
    let Some(byte_len) = (size.width as usize)
        .checked_mul(size.height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
    else {
        return RgbaImage::external_texture_placeholder().clone();
    };
    let palette = LuminousPalette::for_appearance(spec.appearance, spec.accent_hue_deg);
    // The reference premultiplies the light ribbon in display space. Precompose
    // against the canvas here and in WGSL, keeping the external texture opaque.
    let iris = palette.iris.to_srgb();
    let base = palette.base.to_srgb();
    let hue_mix = ((palette.accent_hue_deg - 238.) * 0.04).sin() * 0.5 + 0.5;
    let is_light = spec.appearance == LuminousAppearance::PorcelainLight;

    let w = f64::from(size.width);
    let h = f64::from(size.height);

    let mx = if spec.pointer.0.is_finite() {
        spec.pointer.0.clamp(0.0, 1.0)
    } else {
        0.5
    };
    let my = if spec.pointer.1.is_finite() {
        spec.pointer.1.clamp(0.0, 1.0)
    } else {
        0.35
    };
    let t = if spec.time_secs.is_finite() {
        spec.time_secs * 0.28
    } else {
        0.0
    };

    let mut pixels = vec![0u8; byte_len];
    for py in 0..size.height {
        let v = (f64::from(py) + 0.5) / h;
        for px in 0..size.width {
            let u = (f64::from(px) + 0.5) / w;
            let y = 1. - v;
            let qx = fbm4(u * 2.4 + t, y * 2.4 - t * 0.6);
            let qy = fbm4(u * 2.4 - t * 0.5, y * 2.4 + t * 0.8);
            let f = fbm4(u * 2.8 + qx * 1.45, y * 2.8 + qy * 1.45);
            let ptr = (-((u - mx).powi(2) + (v - my).powi(2)) * 9.5).exp();
            let vignette = 1. - smooth(0.15, 1.15, ((u - 0.5) * 1.15).hypot((y - 0.45) * 1.45));
            let strength = smooth(0.28, 0.82, f)
                * (0.28 + 0.34 * ptr)
                * vignette
                * if is_light { 0.32 } else { 0.85 };
            let a = smooth(0.22, 0.78, f + hue_mix * 0.18);
            let b = smooth(0.55, 0.95, qx) * 0.45;
            let grain = (hash21(f64::from(px), f64::from(py)) - 0.5) * 0.016;
            let [sr, sg, sb] = [0, 1, 2].map(|ch| {
                let cold = f64::from(iris[ch]) * (1. - a) + [0.13, 0.82, 0.93][ch] * a;
                let col = cold * (1. - b) + [0.06, 0.72, 0.50][ch] * b;
                (f64::from(base[ch]) * (1. - 0.95 * strength) + col * strength + grain) as f32
            });
            let idx = ((py as usize) * (size.width as usize) + (px as usize)) * 4;
            pixels[idx] = to_u8(sr);
            pixels[idx + 1] = to_u8(sg);
            pixels[idx + 2] = to_u8(sb);
            pixels[idx + 3] = 255;
        }
    }
    RgbaImage::new(size, pixels)
        .unwrap_or_else(|_| RgbaImage::external_texture_placeholder().clone())
}

fn smooth(low: f64, high: f64, value: f64) -> f64 {
    let u = ((value - low) / (high - low)).clamp(0., 1.);
    u * u * (3. - 2. * u)
}

fn to_u8(channel: f32) -> u8 {
    (channel.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn hash21(x: f64, y: f64) -> f64 {
    // Match the shader's wrapped integer hash even for negative lattice coordinates.
    let h = (x as i32 as u32)
        .wrapping_mul(1_664_525)
        .wrapping_add((y as i32 as u32).wrapping_mul(1_013_904_223));
    let mixed = (h ^ (h >> 16)).wrapping_mul(2_246_822_519);
    f64::from(mixed >> 8) / 16_777_216.0
}

fn value_noise(x: f64, y: f64) -> f64 {
    let ix = x.floor();
    let iy = y.floor();
    let fx = x - ix;
    let fy = y - iy;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash21(ix, iy);
    let b = hash21(ix + 1.0, iy);
    let c = hash21(ix, iy + 1.0);
    let d = hash21(ix + 1.0, iy + 1.0);
    let top = a + (b - a) * ux;
    let bot = c + (d - c) * ux;
    top + (bot - top) * uy
}

fn fbm4(mut x: f64, mut y: f64) -> f64 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    for _ in 0..4 {
        sum += amp * value_noise(x, y);
        x *= 2.02;
        y *= 2.02;
        amp *= 0.5;
    }
    sum
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba8(r, g, b, 255)
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
}
