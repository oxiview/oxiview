//! Measures contrast between two displayed SDR colors. All calculations are independent
//! of platform state and use the same linear-light composition as Scene rendering.

use oxiview_base::Color;

/// Returns the [WCAG 2.1 contrast ratio] in the inclusive range 1 to 21.
///
/// Both colors carry straight alpha. The background is composited over opaque white,
/// then the foreground over the resulting background, in linear sRGB. Supply an
/// already composited background to measure against another canvas. RGB and alpha
/// are limited to the SDR range 0 to 1, with NaN channels treated as zero.
///
/// [WCAG 2.1 contrast ratio]: https://www.w3.org/TR/WCAG21/#dfn-contrast-ratio
#[must_use]
pub fn wcag_contrast_ratio(foreground: Color, background: Color) -> f64 {
    let background = flatten_on_white(background);
    let foreground = over_opaque(foreground, background.to_linear());
    let ink = wcag_luminance(foreground);
    let surface = wcag_luminance(background);
    (ink.max(surface) + 0.05) / (ink.min(surface) + 0.05)
}

/// Returns signed [APCA 0.0.98G-4g] lightness contrast (Lc), positive for dark
/// text on a light background and negative for light text on a dark background.
/// Very low contrast yields zero. Text and background have the same SDR bounds
/// and linear-light composition contract as [`wcag_contrast_ratio`].
///
/// [APCA 0.0.98G-4g]: https://github.com/Myndex/SAPC-APCA/blob/master/documentation/README.md
#[must_use]
pub fn apca_contrast_lc(text: Color, background: Color) -> f64 {
    let background = flatten_on_white(background);
    let text = over_opaque(text, background.to_linear());
    let ink = apca_luminance(text);
    let surface = apca_luminance(background);
    if (ink - surface).abs() < 0.0005 {
        return 0.0;
    }

    let contrast = if surface > ink {
        1.14 * (surface.powf(0.56) - ink.powf(0.57))
    } else {
        1.14 * (surface.powf(0.65) - ink.powf(0.62))
    };
    if contrast.abs() < 0.1 {
        0.0
    } else {
        (contrast - 0.027 * contrast.signum()) * 100.0
    }
}

pub(super) fn flatten_on_white(color: Color) -> Color {
    over_opaque(color, [1.0; 4])
}

fn over_opaque(color: Color, backdrop: [f32; 4]) -> Color {
    let [r, g, b, a] = color.to_linear();
    if a == 1.0 && [r, g, b].into_iter().all(|c| (0.0..=1.0).contains(&c)) {
        return color;
    }
    let alpha = unit_channel(a);
    let blend = |ink: f32, surface: f32| surface + (unit_channel(ink) - surface) * alpha;
    Color::from_linear([
        blend(r, backdrop[0]),
        blend(g, backdrop[1]),
        blend(b, backdrop[2]),
        1.0,
    ])
}

fn unit_channel(value: f32) -> f32 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    }
}

fn wcag_luminance(color: Color) -> f64 {
    let [r, g, b, _] = color.to_linear().map(f64::from);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn apca_luminance(color: Color) -> f64 {
    // APCA's sRGB display response and black soft clamp are part of its own
    // luminance model. Feeding it WCAG relative luminance changes both polarities.
    let [r, g, b, _] = color
        .to_srgb()
        .map(|channel| f64::from(unit_channel(channel)));
    let y = 0.212_672_9 * r.powf(2.4) + 0.715_152_2 * g.powf(2.4) + 0.072_175 * b.powf(2.4);
    if y < 0.022 {
        y + (0.022 - y).powf(1.414)
    } else {
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray(value: u8) -> Color {
        Color::from_rgba8(value, value, value, 255)
    }

    fn assert_close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 0.0001, "{actual} vs {expected}");
    }

    #[test]
    fn wcag_opaque_pairs_match_relative_luminance() {
        assert_eq!(wcag_contrast_ratio(gray(0), gray(255)), 21.0);
        assert_eq!(wcag_contrast_ratio(gray(80), gray(80)), 1.0);
        let red = Color::from_rgba8(255, 0, 0, 255);
        assert_close(wcag_contrast_ratio(red, gray(255)), 3.99848);
    }

    #[test]
    fn wcag_translucent_layers_composite_in_linear_light() {
        let half_black = Color::from_linear([0.0, 0.0, 0.0, 0.5]);
        assert_close(wcag_contrast_ratio(half_black, gray(255)), 1.05 / 0.55);
        assert_close(wcag_contrast_ratio(half_black, half_black), 0.55 / 0.3);
        let invisible = Color::from_rgba8(220, 190, 255, 0);
        assert_eq!(wcag_contrast_ratio(invisible, half_black), 1.0);
    }

    #[test]
    fn wcag_muted_text_group_opacity_drops_below_minimum() {
        let muted = Color::from_rgba8(139, 144, 160, 255);
        let [r, g, b, _] = muted.to_linear();
        let dimmed = Color::from_linear([r, g, b, 0.48]);
        assert!(wcag_contrast_ratio(muted, gray(255)) > 3.0);
        assert_close(wcag_contrast_ratio(dimmed, gray(255)), 1.4909);
    }

    #[test]
    fn apca_reference_pairs_preserve_polarity_and_black_compensation() {
        let ink = Color::from_rgba8(17, 34, 51, 255);
        let surface = Color::from_rgba8(221, 238, 255, 255);
        assert_close(apca_contrast_lc(ink, surface), 91.66831);
        assert_close(apca_contrast_lc(surface, ink), -93.06770);
        assert_close(apca_contrast_lc(gray(0), gray(170)), 58.14626);
        assert_eq!(apca_contrast_lc(gray(135), gray(136)), 0.0);
    }

    #[test]
    fn apca_translucent_text_matches_displayed_color() {
        let visible = Color::from_linear([0.5, 0.5, 0.5, 1.0]);
        let half_black = Color::from_linear([0.0, 0.0, 0.0, 0.5]);
        assert_eq!(
            apca_contrast_lc(half_black, gray(255)),
            apca_contrast_lc(visible, gray(255))
        );
    }

    #[test]
    fn contrast_extended_channels_stay_in_display_range() {
        let extended = Color::from_linear([2.0, f32::INFINITY, 1.0, 4.0]);
        let invalid = Color::from_linear([f32::NAN, -0.5, f32::NEG_INFINITY, 1.0]);
        assert_eq!(wcag_contrast_ratio(extended, invalid), 21.0);
        assert_close(
            apca_contrast_lc(extended, invalid),
            apca_contrast_lc(gray(255), gray(0)),
        );
    }
}
