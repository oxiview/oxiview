//! Photometry, OKLCH contrast, constant-arc-length comet, and Aurora CPU raster tests.

use oxiview_base::{PixelSize, Point, Rect, Size};
use oxiview_luminous::{
    AURORA_LIGHT_FIELD_WGSL, AuroraLightFieldSpec, CometMode, CometTrailOptions,
    DEFAULT_ACCENT_HUE_DEG, LuminousAppearance, LuminousPalette, comet_primitives, contrast_ratio,
    controls::dock::dock_gaussian_scale, oklch_to_srgb, point_on_rounded_rect, render_aurora_cpu,
    rounded_rect_path,
};
use oxiview_scene::Primitive;

#[test]
fn contrast_ratios_meet_wcag_and_luminous_floor_in_both_appearances() {
    for appearance in [
        LuminousAppearance::ObsidianDark,
        LuminousAppearance::PorcelainLight,
    ] {
        let p = LuminousPalette::for_appearance(appearance, DEFAULT_ACCENT_HUE_DEG);
        assert!(
            contrast_ratio(p.text_primary, p.plate) >= 12.0,
            "{appearance:?}: text_primary on plate must be >= 12.0"
        );
        assert!(
            contrast_ratio(p.text_primary, p.base) >= 12.0,
            "{appearance:?}: text_primary on base must be >= 12.0"
        );
        assert!(
            contrast_ratio(p.text_primary, p.obsidian_core) >= 12.0,
            "{appearance:?}: text_primary on obsidian_core must be >= 12.0"
        );
        assert!(
            contrast_ratio(p.text_secondary, p.plate) >= 4.5,
            "{appearance:?}: text_secondary on plate must be >= 4.5"
        );
        assert!(
            contrast_ratio(p.text_secondary, p.base) >= 4.5,
            "{appearance:?}: text_secondary on base must be >= 4.5"
        );
        assert!(
            contrast_ratio(p.cta_fg, p.cta_bg) >= 4.5,
            "{appearance:?}: cta_fg on cta_bg must be >= 4.5"
        );
    }
}

#[test]
fn oklch_accent_hue_shifts_iris_deterministically() {
    let base = LuminousPalette::for_appearance(LuminousAppearance::ObsidianDark, 238.0);
    let shifted = LuminousPalette::for_appearance(LuminousAppearance::ObsidianDark, 190.0);
    assert_ne!(base.iris, shifted.iris);

    let c1 = oklch_to_srgb(0.64, 0.19, 238.0, 1.0);
    let c2 = oklch_to_srgb(0.64, 0.19, 238.0, 1.0);
    assert_eq!(c1, c2);
}

#[test]
fn point_on_rounded_rect_has_constant_arc_length_and_symmetry() {
    // 12:1 aspect ratio command row where naive polar sweep fails badly.
    let rect = Rect::from_origin_size(Point::new(0.0, 0.0), Size::new(480.0, 40.0));
    let radius = 8.0;

    let start = point_on_rounded_rect(rect, radius, 0.0);
    assert!((start.x() - radius).abs() < 1e-6);
    assert!(start.y().abs() < 1e-6);

    // Phase 0.5 is antipodal to phase 0.0 on any centered symmetric rounded rect.
    let mid = point_on_rounded_rect(rect, radius, 0.5);
    assert!((mid.x() - (480.0 - radius)).abs() < 1e-6);
    assert!((mid.y() - 40.0).abs() < 1e-6);

    // Uniform phase steps must yield uniform Euclidean chord lengths along straight edges.
    let steps = 200;
    let mut lengths = Vec::with_capacity(steps);
    for i in 0..steps {
        let p0 = point_on_rounded_rect(rect, radius, (i as f64) / (steps as f64));
        let p1 = point_on_rounded_rect(rect, radius, ((i + 1) as f64) / (steps as f64));
        let dx = p1.x() - p0.x();
        let dy = p1.y() - p0.y();
        lengths.push((dx * dx + dy * dy).sqrt());
    }
    let min_len = lengths.iter().copied().fold(f64::INFINITY, f64::min);
    let max_len = lengths.iter().copied().fold(0.0_f64, f64::max);
    // Chord vs arc curvature differs by < 2% at 200 samples.
    assert!(
        max_len / min_len < 1.03,
        "arc-length step ratio too large: min={min_len}, max={max_len}"
    );
}

#[test]
fn comet_primitives_emit_expected_passes_and_validate_geometry() {
    let palette = LuminousPalette::default();
    let rect = Rect::from_origin_size(Point::new(0.0, 0.0), Size::new(300.0, 120.0));

    let path = rounded_rect_path(rect, 14.0).expect("valid rounded rect path");
    assert!(path.commands().len() >= 10);

    let single = comet_primitives(rect, 0.25, &CometTrailOptions::default(), &palette)
        .expect("single comet primitives");
    assert_eq!(single.len(), 4);
    assert!(matches!(single[0], Primitive::StrokePath(_, _, _)));

    let dual = comet_primitives(
        rect,
        0.25,
        &CometTrailOptions::default().mode(CometMode::DualFiber),
        &palette,
    )
    .expect("dual fiber primitives");
    assert_eq!(dual.len(), 7);

    let legacy = comet_primitives(
        rect,
        0.25,
        &CometTrailOptions::default().mode(CometMode::LegacyPolarCompare),
        &palette,
    )
    .expect("legacy polar compare");
    assert_eq!(legacy.len(), 2);

    let invalid = Rect::from_origin_size(Point::new(0.0, 0.0), Size::new(0.0, 40.0));
    assert!(rounded_rect_path(invalid, 8.0).is_err());
}

#[test]
fn render_aurora_cpu_is_deterministic_and_wgsl_has_entry_points() {
    assert!(AURORA_LIGHT_FIELD_WGSL.contains("fn vs_main"));
    assert!(AURORA_LIGHT_FIELD_WGSL.contains("fn fs_main"));

    let spec = AuroraLightFieldSpec {
        time_secs: 1.25,
        pointer: (0.4, 0.6),
        accent_hue_deg: 238.0,
        appearance: LuminousAppearance::ObsidianDark,
    };
    let size = PixelSize {
        width: 32,
        height: 16,
    };
    let a = render_aurora_cpu(spec, size);
    let b = render_aurora_cpu(spec, size);
    assert_eq!(a, b);
    assert_eq!(a.width(), 32);
    assert_eq!(a.height(), 16);

    let light = render_aurora_cpu(
        AuroraLightFieldSpec {
            appearance: LuminousAppearance::PorcelainLight,
            ..spec
        },
        size,
    );
    assert_ne!(a.pixels(), light.pixels());
}

#[test]
fn dock_gaussian_magnification_matches_formula() {
    let peak = dock_gaussian_scale(0.0);
    assert!((peak - 1.46).abs() < 1e-9);
    let at_sigma = dock_gaussian_scale(56.0);
    let expected = 1.0 + 0.46 * (-0.5_f64).exp();
    assert!((at_sigma - expected).abs() < 1e-9);
    assert!(dock_gaussian_scale(400.0) < 1.001);
}
