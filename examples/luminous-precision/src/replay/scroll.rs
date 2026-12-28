//! Window-free GPU regression for the two scenic repaint boundaries in case 09.

use super::{Replay, Result, SIZE, STEP};
use oxiview::{PixelSize, Point, desktop::WindowEvent};
use oxiview_render_wgpu::{OffscreenTarget, RenderContext};
use std::time::{Duration, Instant};

const SCALE: f64 = 2.0;
const STEPS: usize = 24;

#[test]
#[expect(
    clippy::print_stdout,
    reason = "--nocapture reports machine-dependent timing separately from the cache assertions"
)]
fn scrolling_glass_after_warmup_reuses_both_scenic_layers() -> Result<()> {
    let gpu = RenderContext::new()?;
    let mut target = gpu.create_offscreen_target(PixelSize {
        width: 2880,
        height: 1840,
    })?;
    let mut replay = Replay::new(false)?;
    replay.advance_frames(48)?;
    let studio = replay.region("Clear Glass Studio Workbench")?;
    let offset = replay.window.tree().layout_bounds(studio)?.origin().y() - 380.;
    replay.scroll_stage(offset.round())?;
    for _ in 0..4 {
        draw(&mut replay, &mut target)?;
    }
    let before = gpu.layer_cache_stats()?;
    let images = gpu.large_image_cache_stats()?;
    assert!(images.resident_images >= 2, "both images must be warm");
    let mut times = [Duration::ZERO; STEPS];
    for (i, duration) in times.iter_mut().enumerate() {
        let old = replay.window.tree().bounds(studio)?.origin().y();
        let start = Instant::now();
        let dy = if i < STEPS / 2 { 5.0 } else { -5.0 };
        replay.send(WindowEvent::Wheel {
            position: Point::new(560., 610.),
            delta_x: 0.,
            delta_y: dy,
            timestamp: replay.time + STEP,
        })?;
        draw(&mut replay, &mut target)?;
        *duration = start.elapsed();
        let y = replay.window.tree().bounds(studio)?.origin().y();
        assert!(
            (old - y - dy).abs() < 0.01,
            "Expected {dy} pt of scroll, got {}",
            old - y
        );
    }
    let after = gpu.layer_cache_stats()?;
    let hits = after.hits - before.hits;
    let misses = after.misses - before.misses;
    let uploads = gpu.large_image_cache_stats()?.uploads - images.uploads;
    let bypasses = after.bypasses - before.bypasses;
    let rate = 100. * hits as f64 / (hits + misses + bypasses).max(1) as f64;
    times.sort_unstable();
    let ms = |n: usize| times[n].as_secs_f64() * 1e3;
    println!(
        "Case 09 · {STEPS} frames at 2x · wheel to GPU completion p50 {:.2} ms, p95 {:.2} ms · {hits} hits ({rate:.1}%), {misses} rasterizations, {bypasses} bypasses, {uploads} large uploads",
        ms(STEPS / 2 - 1),
        ms((STEPS * 95).div_ceil(100) - 1)
    );
    assert!(hits >= 2 * STEPS as u64);
    assert_eq!((misses, bypasses, uploads), (0, 0, 0));
    if let Ok(limit) = std::env::var("OXIVIEW_SCROLL_09_P95_MS") {
        let ceiling = limit.parse::<f64>()?;
        assert!(ceiling.is_finite() && ceiling > 0.);
        assert!(
            ms((STEPS * 95).div_ceil(100) - 1) <= ceiling,
            "scroll p95 exceeded {ceiling} ms"
        );
    }
    // Half a device pixel cannot reuse an aligned text or image raster. The
    // immutable source textures must survive the bypass and the return trip.
    replay.scroll_stage(offset.round() + 0.25)?;
    draw(&mut replay, &mut target)?;
    let fractional = gpu.layer_cache_stats()?;
    assert!(fractional.bypasses >= after.bypasses + 2);
    replay.scroll_stage(offset.round() + 0.5)?;
    draw(&mut replay, &mut target)?;
    assert!(gpu.layer_cache_stats()?.hits >= fractional.hits + 2);
    assert_eq!(gpu.large_image_cache_stats()?.uploads, images.uploads);
    Ok(())
}

fn draw(replay: &mut Replay, target: &mut OffscreenTarget) -> Result<()> {
    replay.frame()?;
    let frame = replay.window.tree_mut().paint(SIZE, SCALE)?;
    target.render_and_wait(&frame.scene, frame.root)?;
    Ok(())
}
