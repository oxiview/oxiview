//! Photometry, OKLCH contrast, constant-arc-length comet, and Aurora CPU raster tests.

use oxiview_base::{PixelSize, Point, Rect, Size};
use oxiview_luminous::{
    AURORA_LIGHT_FIELD_WGSL, AuroraLightFieldSpec, CometBorderTrail, CometFrame, CometMode,
    CometPreset, CometTrailOptions, DEFAULT_ACCENT_HUE_DEG, LuminousAppearance, LuminousPalette,
    comet_primitives, contrast_ratio, controls::dock::dock_gaussian_scale, oklch_to_srgb,
    point_on_rounded_rect, render_aurora_cpu, rounded_rect_path,
};
use oxiview_scene::{Brush, Primitive};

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
    // A straight span has one continuous gradient with a rising wake, a
    // small peak and a fading leading edge. Turns split only at tangencies.
    let Some(Primitive::StrokePath(_, _, Brush::LinearGradient(_, _, stops))) = single.last()
    else {
        panic!("missing rim gradient");
    };
    let opacity: Vec<_> = stops.iter().map(|s| s.color.to_srgb()[3]).collect();
    assert!(opacity.len() >= 8);
    let peak = opacity.len() - 3;
    assert!(opacity[..=peak].windows(2).all(|p| p[0] < p[1]));
    assert!(opacity[peak..].windows(2).all(|p| p[0] > p[1]));
    assert!(opacity[2] < opacity[peak] / 3.0);
    assert_eq!(opacity[0], 0.);
    assert!(opacity[peak + 2] < 1e-5);
    assert!(matches!(single[0], Primitive::StrokePath(_, _, _)));

    let dual = comet_primitives(
        rect,
        0.25,
        &CometTrailOptions::default().mode(CometMode::DualFiber),
        &palette,
    )
    .expect("dual fiber primitives");
    assert_eq!(dual.len(), single.len() * 2 - 1);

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

#[test]
fn comet_invalid_fractions_return_errors_before_clamping() {
    let palette = LuminousPalette::default();
    let rect = Rect::new(0., 0., 100., 50.);
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for options in [
            CometTrailOptions::default().tail_fraction(bad),
            CometTrailOptions {
                body_fraction: bad,
                ..Default::default()
            },
            CometTrailOptions {
                core_fraction: bad,
                ..Default::default()
            },
        ] {
            assert!(comet_primitives(rect, 0.1, &options, &palette).is_err());
        }
    }
    for span in [-1., 0., 0.02, 0.5, 2.] {
        assert!(
            comet_primitives(
                rect,
                1.,
                &CometTrailOptions::default().tail_fraction(span),
                &palette
            )
            .is_ok()
        );
    }
}

#[test]
fn iris_default_hue_is_continuous_in_both_appearances() {
    for appearance in [
        LuminousAppearance::ObsidianDark,
        LuminousAppearance::PorcelainLight,
    ] {
        let iris = |hue| {
            LuminousPalette::for_appearance(appearance, hue)
                .iris
                .to_linear()
        };
        for hue in [237., 239.] {
            assert!(
                iris(hue)
                    .iter()
                    .zip(iris(238.))
                    .all(|(a, b)| (a - b).abs() < 0.03)
            );
        }
    }
}

#[test]
fn comet_profiles_bound_the_inner_light_and_keep_both_heads_on_the_rim() {
    let p = LuminousPalette::default();
    let rect = Rect::new(20., 100., 660., 140.);
    assert_eq!(CometTrailOptions::default().preset, CometPreset::Subtle);
    let mut last = 0.;
    for (profile, depth) in [
        (CometPreset::Subtle, 6.),
        (CometPreset::Standard, 9.),
        (CometPreset::Showcase, 12.),
    ] {
        let opts = CometTrailOptions::default()
            .preset(profile)
            .mode(CometMode::DualFiber);
        let mut brightest = 0_f32;
        for phase in [0., 0.28, 0.46, 0.49, 0.5, 0.995] {
            let draws = comet_primitives(rect, phase, &opts, &p).unwrap();
            let mut peaks = 0;
            for draw in &draws[1..] {
                let Primitive::StrokePath(path, style, Brush::LinearGradient(_, _, stops)) = draw
                else {
                    panic!("the glow must stay on the perimeter")
                };
                assert!(style.width <= depth);
                assert!(!style.trimmed_commands(path).unwrap().is_empty());
                assert!(
                    stops
                        .windows(2)
                        .all(|pair| pair[0].position < pair[1].position)
                );
                for stop in stops {
                    let alpha = stop.color.to_srgb()[3];
                    brightest = brightest.max(alpha);
                    if stop.color.to_srgb()[0] > 0.9 && alpha > 0.7 {
                        peaks += 1;
                    }
                }
            }
            assert!(peaks >= 2);
        }
        assert!(brightest > last);
        last = brightest;
    }
    let off = CometFrame {
        phase: 0.4,
        intensity: 0.,
        active: false,
    };
    let options = CometTrailOptions::default().mode(CometMode::OneShot);
    let out = CometBorderTrail::primitives(rect, off, &options, &p).unwrap();
    assert!(matches!(
        &out[..],
        [Primitive::StrokePath(_, _, Brush::Solid(_))]
    ));
}

#[test]
fn peak_remains_visible_on_both_surfaces_and_respects_custom_ink() {
    let rect = Rect::new(0., 0., 554., 36.);
    let opts = CometTrailOptions::default().radius(8.);
    for theme in [
        LuminousAppearance::PorcelainLight,
        LuminousAppearance::ObsidianDark,
    ] {
        let p = LuminousPalette::for_appearance(theme, DEFAULT_ACCENT_HUE_DEG);
        let peak = |options| {
            let draws = comet_primitives(rect, 0.25, &options, &p).unwrap();
            let Some(Primitive::StrokePath(_, _, Brush::LinearGradient(_, _, stops))) =
                draws.last()
            else {
                panic!("missing border")
            };
            stops
                .iter()
                .map(|stop| stop.color)
                .max_by(|a, b| a.to_srgb()[3].total_cmp(&b.to_srgb()[3]))
                .unwrap()
        };
        assert!(contrast_ratio(peak(opts), p.obsidian_core) > 3.);
        let custom = peak(opts.with_colors(p.cyan, p.iris, p.rose));
        assert_eq!(custom.to_srgb()[..3], p.rose.to_srgb()[..3]);
    }
}
