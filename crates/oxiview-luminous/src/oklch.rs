//! Pure-Rust OKLCH-to-sRGB conversion and WCAG 2.1 contrast photometry.

use oxiview_base::Color;

/// Converts perceptual OKLCH coordinates (`l` in `0..=1`, `c >= 0`, `h_deg` in degrees,
/// `alpha` in `0..=1`) into a straight-alpha sRGB [`Color`].
///
/// Out-of-gamut channels are clamped to `[0.0, 1.0]` in linear sRGB before sRGB encoding.
#[must_use]
pub fn oklch_to_srgb(l: f64, c: f64, h_deg: f64, alpha: f64) -> Color {
    let l = if l.is_finite() {
        l.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let c = if c.is_finite() { c.max(0.0) } else { 0.0 };
    let h_rad = if h_deg.is_finite() {
        h_deg.to_radians()
    } else {
        0.0
    };
    let alpha = if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        1.0
    };

    let a = c * h_rad.cos();
    let b = c * h_rad.sin();

    // OKLab to LMS cube roots (Bjorn Ottosson's standard matrix).
    let l_ = l + 0.396_337_777_4 * a + 0.215_803_757_3 * b;
    let m_ = l - 0.105_561_345_8 * a - 0.063_854_172_8 * b;
    let s_ = l - 0.089_484_177_5 * a - 1.291_485_548_0 * b;

    let l_lin = l_ * l_ * l_;
    let m_lin = m_ * m_ * m_;
    let s_lin = s_ * s_ * s_;

    // LMS to linear sRGB.
    let r = (4.076_741_662_1 * l_lin - 3.307_711_591_3 * m_lin + 0.230_969_929_2 * s_lin)
        .clamp(0.0, 1.0);
    let g = (-1.268_438_004_6 * l_lin + 2.609_757_401_1 * m_lin - 0.341_319_396_5 * s_lin)
        .clamp(0.0, 1.0);
    let bl = (-0.004_196_086_3 * l_lin - 0.703_418_614_7 * m_lin + 1.707_614_701_0 * s_lin)
        .clamp(0.0, 1.0);

    Color::from_linear([r as f32, g as f32, bl as f32, alpha as f32])
}

/// Computes the WCAG 2.1 relative luminance of a color in `[0.0, 1.0]`.
#[must_use]
pub fn relative_luminance(color: Color) -> f64 {
    let [r, g, b, _] = color.to_linear();
    let r = f64::from(r).clamp(0.0, 1.0);
    let g = f64::from(g).clamp(0.0, 1.0);
    let b = f64::from(b).clamp(0.0, 1.0);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Computes the WCAG 2.1 contrast ratio between `foreground` and `background` (`1.0..=21.0`).
///
/// Translucent foregrounds are alpha-composited over `background` in straight sRGB before
/// measuring luminance.
#[must_use]
pub fn contrast_ratio(foreground: Color, background: Color) -> f64 {
    let fg = composite_over(foreground, background);
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(background);
    let (lighter, darker) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (lighter + 0.05) / (darker + 0.05)
}

/// Returns a copy of `color` with its alpha channel replaced by `alpha` (`0.0..=1.0`).
#[must_use]
pub fn with_alpha(color: Color, alpha: f32) -> Color {
    let [r, g, b, _] = color.to_srgb();
    let a = if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        0.0
    };
    Color::from_srgb([r, g, b, a])
}

fn composite_over(fg: Color, bg: Color) -> Color {
    let [fr, fg_g, fb, fa] = fg.to_srgb();
    if fa >= 0.9999 {
        return fg;
    }
    let [br, bg_g, bb, _] = bg.to_srgb();
    let inv = 1.0 - fa.clamp(0.0, 1.0);
    Color::from_srgb([
        fr * fa + br * inv,
        fg_g * fa + bg_g * inv,
        fb * fa + bb * inv,
        1.0,
    ])
}
