//! Exercises the declared transform domain and sparse patch precedence.

use oxiview_style::{Length, Style, StylePatch, Theme, TransformOrigin};

#[test]
fn sparse_origins_and_scale_validate_and_keep_explicit_defaults() {
    let mut style = Style::default();
    assert_eq!(style.transform_origin, TransformOrigin::TOP_LEFT);
    assert_eq!(style.scale, 1.0);
    let mut patch = StylePatch {
        scale: Some(0.0),
        transform_origin: Some(TransformOrigin::new(
            Length::Points(-8.0),
            Length::Percent(1.5),
        )),
        ..StylePatch::default()
    };
    assert_eq!(patch.validate(), Ok(()));
    patch.apply_to(&mut style);
    assert_eq!(style.scale, 0.0);
    assert_eq!(Some(style.transform_origin), patch.transform_origin);
    patch.overlay(StylePatch {
        scale: Some(1.0),
        transform_origin: Some(TransformOrigin::TOP_LEFT),
        ..StylePatch::default()
    });
    patch.apply_to(&mut style);
    assert_eq!(style, Style::default());
    for value in [
        Length::Auto,
        Length::Percent(f64::INFINITY),
        Length::Points(f64::NAN),
    ] {
        for origin in [
            TransformOrigin::new(value, Length::Points(0.0)),
            TransformOrigin::new(Length::Points(0.0), value),
        ] {
            patch.transform_origin = Some(origin);
            assert_eq!(patch.validate().unwrap_err().property, "transform_origin");
        }
    }
    patch.transform_origin = None;
    for scale in [-0.01, f64::NAN, f64::INFINITY] {
        patch.scale = Some(scale);
        assert_eq!(patch.validate().unwrap_err().property, "scale");
    }
    for scale in ["-0.01", "nan", "inf", "'0.98'"] {
        let theme = Theme::from_toml(&format!("version = 1\n[rules.button]\nscale = {scale}"));
        assert_eq!(theme.unwrap_err().key(), "rules.button.scale");
    }
}
