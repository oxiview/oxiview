//! Checks Gaussian standard deviations, sparse overrides, and theme input diagnostics.

use oxiview_style::{Style, StylePatch, Theme};

#[test]
fn blur_patches_preserve_explicit_zero_and_reject_invalid_sigma() {
    let mut style = Style::default();
    let mut patch = StylePatch {
        blur: Some(4.0),
        backdrop_blur: Some(12.0),
        ..Default::default()
    };
    patch.overlay(StylePatch {
        backdrop_blur: Some(0.0),
        ..Default::default()
    });
    patch.apply_to(&mut style);
    assert_eq!((style.blur, style.backdrop_blur), (4.0, 0.0));
    for property in ["blur", "backdrop_blur"] {
        for invalid in [-1.0, f64::NAN, f64::INFINITY] {
            let mut patch = StylePatch::default();
            if property == "blur" {
                patch.blur = Some(invalid);
            } else {
                patch.backdrop_blur = Some(invalid);
            }
            assert_eq!(patch.validate().unwrap_err().property, property);
        }
        for invalid in ["-1", "nan", "inf", "'12'"] {
            let source = format!("version = 1\n[rules.panel]\n{property} = {invalid}");
            assert_eq!(
                Theme::from_toml(&source).unwrap_err().key(),
                format!("rules.panel.{property}")
            );
        }
    }
}
