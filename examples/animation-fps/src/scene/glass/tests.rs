//! Verify the encoded workload and record readback-free frame completion times.
use super::{Glass, Primitive, Quality, Size, sweep};
use crate::{HEIGHT, Result, WIDTH, scene::MotionView};
use clap::ValueEnum;
use oxiview_platform::PhysicalSize;
use oxiview_render_wgpu::{OffscreenTarget, RenderContext};
use oxiview_scene::{EncodedOperation, PixelSize};
use std::time::{Duration, Instant};

#[test]
fn sweep_repeats_each_backdrop_and_depth_three_times() {
    let cases = sweep(Quality::Exact);
    assert_eq!(cases.len(), 36);
    for layers in [0, 1, 2, 4, 8, 16] {
        for moving in [true, false] {
            let case = Glass {
                quality: Quality::Exact,
                layers,
                moving,
                sigma_pt: 16,
            };
            assert_eq!(cases.iter().filter(|c| **c == case).count(), 3);
            let draw = |ms| case.content(Size::new(912., 420.), Duration::from_millis(ms), 32);
            assert_eq!(draw(0) != draw(100), moving);
        }
    }
}

#[test]
fn painted_stack_keeps_all_filters_over_the_same_center() -> Result<()> {
    let mut view = MotionView::build(Some(Glass {
        quality: Quality::Exact,
        layers: 16,
        moving: true,
        sigma_pt: 16,
    }))?;
    let frame = view.paint(
        Duration::ZERO,
        32,
        PhysicalSize {
            width: WIDTH,
            height: HEIGHT,
        },
        1.,
    )?;
    let encoded = frame.scene.encode(frame.root)?;
    let mut count = 0;
    for op in encoded.operations() {
        if let EncodedOperation::Draw {
            primitive: Primitive::BackdropBlur { rect, sigma, .. },
            ..
        } = op
        {
            let [x, y, right, bottom] = rect.edges();
            assert!(x < 456. && right > 456. && y < 210. && bottom > 210.);
            assert_eq!((right - x, bottom - y, *sigma), (480., 240., 16.));
            count += 1;
        }
    }
    assert_eq!(count, 16);
    Ok(())
}

#[test]
fn accelerated_sweeps_keep_a_distinct_filter_and_overlay_per_pane() -> Result<()> {
    for (quality, expected) in [
        (Quality::Adaptive, super::BlurQuality::Adaptive),
        (Quality::DualKawase, super::BlurQuality::DualKawase),
    ] {
        for case in sweep(quality) {
            let draw = case.content(Size::new(912., 420.), Duration::ZERO, 32);
            let count = usize::from(case.layers);
            let panes = &draw[draw.len() - count * 3..];
            for [filter, tint, outline] in panes.as_chunks::<3>().0 {
                let Primitive::BackdropGroup(group) = filter else {
                    return Err("expected one filter per pane".into());
                };
                assert_eq!(group.quality, expected);
                assert_eq!(group.sigma, 16.);
                assert_eq!(group.panes.len(), 1);
                assert!(matches!(tint, Primitive::Fill(..)));
                assert!(matches!(outline, Primitive::Stroke(..)));
            }
        }
    }
    Ok(())
}

fn selected_quality() -> Result<Quality> {
    match std::env::var("OXIVIEW_GLASS_QUALITY") {
        Ok(value) => Ok(Quality::from_str(&value, false)?),
        Err(std::env::VarError::NotPresent) => Ok(Quality::Exact),
        Err(error) => Err(error.into()),
    }
}

const SAMPLES: usize = 60;
const WARM: usize = 10;

#[expect(
    clippy::print_stdout,
    reason = "Tabular diagnostics from an explicit release probe"
)]
fn sample(
    context: &RenderContext,
    target: &mut OffscreenTarget,
    scale: u32,
    case: Glass,
) -> Result<()> {
    let mut view = MotionView::build(Some(case))?;
    let size = PhysicalSize {
        width: WIDTH * scale,
        height: HEIGHT * scale,
    };
    let mut before = context.layer_cache_stats()?;
    let mut elapsed = Vec::with_capacity(SAMPLES);
    for i in 0..WARM + SAMPLES {
        if i == WARM {
            before = context.layer_cache_stats()?;
        }
        let phase = Duration::from_secs_f64(i as f64 / 120.);
        let start = Instant::now();
        let frame = view.paint(phase, 32, size, f64::from(scale))?;
        target.render_and_wait(&frame.scene, frame.root)?;
        if i >= WARM {
            elapsed.push(start.elapsed().as_secs_f64() * 1000.);
        }
    }
    let after = context.layer_cache_stats()?;
    let hits = after.hits - before.hits;
    let misses = after.misses - before.misses;
    let measured = u64::try_from(SAMPLES)?;
    assert_eq!(
        (hits, misses),
        if case.moving {
            (0, measured)
        } else {
            (measured, 0)
        }
    );
    elapsed.sort_unstable_by(f64::total_cmp);
    println!(
        "glass,{scale},{},{},{},{hits},{misses},{:.3},{:.3},{:.3},{}",
        case.layers,
        case.moving,
        case.sigma_pt,
        elapsed[(SAMPLES - 1) / 2],
        elapsed[(SAMPLES * 95).div_ceil(100) - 1],
        elapsed[SAMPLES - 1],
        case.quality.name()
    );
    Ok(())
}

#[test]
#[ignore = "Release GPU diagnostic with per-frame completion waits"]
fn glass_stack_offscreen_completion() -> Result<()> {
    let quality = selected_quality()?;
    let context = RenderContext::new()?;
    for scale in [1, 2] {
        let mut target = context.create_offscreen_target(PixelSize {
            width: WIDTH * scale,
            height: HEIGHT * scale,
        })?;
        for cases in sweep(quality).as_chunks::<12>().0 {
            for &case in cases {
                sample(&context, &mut target, scale, case)?;
            }
            for sigma_pt in [4, 30] {
                sample(
                    &context,
                    &mut target,
                    scale,
                    Glass {
                        quality,
                        layers: 4,
                        moving: true,
                        sigma_pt,
                    },
                )?;
            }
        }
    }
    Ok(())
}

#[cfg(all(feature = "blur-profile", not(target_arch = "wasm32")))]
#[test]
#[ignore = "Run alone with an opt-in GPU timestamp device"]
#[expect(
    clippy::print_stdout,
    reason = "Print per-sample stage timestamp diagnostics"
)]
fn glass_stack_gpu_profile() -> Result<()> {
    let quality = selected_quality()?;
    let context = RenderContext::new_for_profiling()?;
    let size = PhysicalSize {
        width: WIDTH * 2,
        height: HEIGHT * 2,
    };
    let mut target = context.create_offscreen_target(PixelSize {
        width: size.width,
        height: size.height,
    })?;
    for layers in [4, 8, 16] {
        let mut view = MotionView::build(Some(Glass {
            quality,
            layers,
            moving: true,
            sigma_pt: 16,
        }))?;
        for i in 0..WARM + SAMPLES {
            let phase = Duration::from_secs_f64(i as f64 / 120.);
            let frame = view.paint(phase, 32, size, 2.)?;
            let profile = target.profile_and_wait(&frame.scene, frame.root)?;
            if i < WARM {
                continue;
            }
            println!(
                "glass-gpu,{},{layers},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                quality.name(),
                i - WARM,
                profile.horizontal_ns,
                profile.vertical_ns,
                profile.composite_ns,
                profile.down_ns,
                profile.up_ns,
                profile.horizontal_passes,
                profile.vertical_passes,
                profile.composite_passes,
                profile.down_passes,
                profile.up_passes,
                profile.copy_bytes,
                profile.effect_flushes
            );
        }
    }
    Ok(())
}
