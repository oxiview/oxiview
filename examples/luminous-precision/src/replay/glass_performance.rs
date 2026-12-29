//! Exercise the native Luminous host at 2× using a readback-free offscreen target.
//! GPU times include encoding and a completion fence. They are not display timings.

use super::{
    Application, FrameKind, FrameTiming, Host, ManagedWindow, Mode, PhysicalSize, QuietWake,
    Replay, Result, Scheduler, UiTree, WindowEvent, WindowWaker,
};
use oxiview::{
    NodeId, PixelSize, Point, Size,
    desktop::{PointerButton, ResizeToken, WindowId},
};
use oxiview_render_wgpu::{OffscreenTarget, RenderContext};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const TICK: Duration = Duration::from_nanos(8_333_333);

struct Probe {
    replay: Replay,
    gpu: RenderContext,
    target: OffscreenTarget,
    size: PhysicalSize,
    studio: NodeId,
    viewport: NodeId,
}

#[derive(Default)]
struct Samples {
    ui: Vec<f64>,
    gpu: Vec<f64>,
    total: Vec<f64>,
    counts: Counts,
}

#[derive(Debug, Default)]
struct Counts {
    layouts: u64,
    builds: u64,
    visits: u64,
    hits: u64,
    misses: u64,
    bypasses: u64,
    uploads: u64,
    animated: u64,
}

impl Samples {
    #[expect(
        clippy::print_stdout,
        reason = "Offscreen diagnostic output under --nocapture"
    )]
    fn report(&mut self, name: &str) {
        let n = self.total.len();
        assert!(n > 0, "No {name} samples");
        let quantiles = |times: &mut Vec<f64>| {
            times.sort_unstable_by(f64::total_cmp);
            format!(
                "{:.2}/{:.2}/{:.2}",
                times[(n - 1) / 2],
                times[(n * 95).div_ceil(100) - 1],
                times[n - 1]
            )
        };
        println!(
            "{name:<21} n={n:3} UI={} encode+wait={} total={} ms (p50/p95/max), {:?}",
            quantiles(&mut self.ui),
            quantiles(&mut self.gpu),
            quantiles(&mut self.total),
            self.counts
        );
    }

    fn assert_retained(&self) {
        let c = &self.counts;
        assert_eq!((c.layouts, c.builds, c.uploads), (0, 0, 0));
    }
}

impl Probe {
    fn new(width: u32, height: u32) -> Result<Self> {
        let gpu = RenderContext::new()?;
        let size = PhysicalSize {
            width: 2 * width,
            height: 2 * height,
        };
        let target = gpu.create_offscreen_target(PixelSize {
            width: size.width,
            height: size.height,
        })?;
        let mut tree = UiTree::new()?;
        let host = Host::mount(&mut tree, Mode::Interactive)?;
        let mut replay = Replay {
            window: ManagedWindow::new(tree, Size::new(f64::from(width), f64::from(height)), host),
            scheduler: Scheduler::default(),
            waker: WindowWaker::new(Arc::new(QuietWake)),
            time: Duration::ZERO,
        };
        replay.send(WindowEvent::Resized {
            display_sync: false,
            physical_size: size,
            scale_factor: 2.,
            predicted_presentation_timestamp: TICK,
            refresh_interval: TICK,
            token: ResizeToken::new(WindowId::new(1), 1),
        })?;
        replay.advance_frames(220)?;
        let studio = replay.region("Clear Glass Studio Workbench")?;
        let handles = &replay.window.host().state.handles;
        let viewport = handles.viewport.get().ok_or("Missing stage viewport")?;
        let mut probe = Self {
            replay,
            gpu,
            target,
            size,
            studio,
            viewport,
        };
        let start = probe.y()? - f64::from(height) + 108.;
        probe.sample(&mut Samples::default(), Some(probe.wheel(start.round())))?;
        Ok(probe)
    }

    fn y(&self) -> Result<f64> {
        Ok(self.replay.window.tree().bounds(self.studio)?.origin().y())
    }

    fn wheel(&self, dy: f64) -> WindowEvent {
        WindowEvent::Wheel {
            position: Point::new(560., 610.),
            delta_x: 0.,
            delta_y: dy,
            timestamp: self.replay.time + TICK / 2,
        }
    }

    fn sample(&mut self, out: &mut Samples, event: Option<WindowEvent>) -> Result<()> {
        let r = &mut self.replay;
        let before = r.window.tree().diagnostics();
        let layers = self.gpu.layer_cache_stats()?;
        let images = self.gpu.large_image_cache_stats()?;
        let start = Instant::now();
        if let Some(input) = event {
            r.window.event(&input, &mut r.scheduler, &r.waker)?;
        }
        r.time += TICK;
        r.scheduler.frame();
        let timing = FrameTiming {
            predicted_presentation_timestamp: r.time,
            refresh_interval: TICK,
            kind: FrameKind::Vsync,
        };
        r.window.event(
            &WindowEvent::Frame {
                predicted_presentation_timestamp: r.time,
                refresh_interval: TICK,
            },
            &mut r.scheduler,
            &r.waker,
        )?;
        let painted = r.window.paint(timing, self.size, 2.)?;
        let ui = start.elapsed();
        self.target.render_and_wait(&painted.scene, painted.root)?;
        let total = start.elapsed();
        let latency = r.scheduler.produced(timing, r.time);
        r.scheduler
            .set_ui_frame_demand(r.window.tree().frame_demand());
        r.window.frame_submitted(oxiview::window::FrameSubmission {
            timing,
            submission_timestamp: r.time,
            latency,
        });
        let after = r.window.tree().diagnostics();
        let end = self.gpu.layer_cache_stats()?;
        out.ui.push(ui.as_secs_f64() * 1000.);
        out.gpu.push((total - ui).as_secs_f64() * 1000.);
        out.total.push(total.as_secs_f64() * 1000.);
        let out = &mut out.counts;
        out.layouts += after.layout_passes - before.layout_passes;
        out.builds += after.scene_builds - before.scene_builds;
        out.visits += after.paint_node_visits - before.paint_node_visits;
        out.hits += end.hits - layers.hits;
        out.misses += end.misses - layers.misses;
        out.bypasses += end.bypasses - layers.bypasses;
        out.uploads += self.gpu.large_image_cache_stats()?.uploads - images.uploads;
        out.animated += u64::from(r.window.tree().frame_demand().style_animation);
        Ok(())
    }

    fn drift(&mut self) -> Result<()> {
        self.frames("upper edge live", 16)?;
        let mut aligned = Samples::default();
        let mut fractional = Samples::default();
        let mut bottom = Samples::default();
        let tree = self.replay.window.tree();
        let max = tree.scroll_max_offset(self.viewport)?.y();
        for _ in 0..200 {
            let tree = self.replay.window.tree();
            let offset = tree.scroll_offset(self.viewport)?.y();
            let dy = (max - offset).min(5.25);
            if dy < 0.001 {
                break;
            }
            let before = self.y()?;
            // A 5.25 pt delta alternates integral and half-device-pixel
            // translations until the last frame clamps to the content extent.
            let full =
                tree.bounds(self.studio)?.edges()[3] <= self.replay.window.viewport().height();
            let phase = if full {
                &mut bottom
            } else if ((offset + dy) * 2.).fract() > 0.001 {
                &mut fractional
            } else {
                &mut aligned
            };
            self.sample(phase, Some(self.wheel(dy)))?;
            let moved = before - self.y()?;
            assert!(
                (moved - dy).abs() < 0.01,
                "Expected {dy} points of scroll, got {moved} at y={before}"
            );
        }
        assert!((self.replay.window.tree().scroll_offset(self.viewport)?.y() - max).abs() < 0.001);

        aligned.report("scroll aligned");
        fractional.report("scroll half pixel");
        bottom.report("scroll to bottom");
        // Each repeating device-pixel phase must reuse its own panel, even
        // when scrolling alternates integral and half-device-pixel positions.
        assert!(aligned.counts.hits > 0 && fractional.counts.hits > 0);
        // The surface owns both images. Moving it must not upload them again.
        let mut uploads = 0;
        for c in [&aligned.counts, &fractional.counts, &bottom.counts] {
            assert_eq!((c.layouts, c.builds), (0, 0));
            uploads += c.uploads;
        }
        assert!(
            uploads <= 1,
            "Unexpected image uploads during scroll: {uploads}"
        );
        Ok(())
    }

    fn frames(&mut self, name: &str, count: usize) -> Result<Samples> {
        let mut samples = Samples::default();
        for _ in 0..count {
            self.sample(&mut samples, None)?;
        }
        samples.report(name);
        Ok(samples)
    }

    fn interact(&mut self) -> Result<()> {
        // Forced repaints at the clamp isolate the cost of the full scene.
        // The active count reports whether the host actually requested motion.
        let still = self.frames("bottom repaint", 24)?;
        still.assert_retained();
        assert_eq!(still.counts.animated, 0);
        let handles = &self.replay.window.host().state.handles;
        let glass = handles
            .clear_glass
            .borrow()
            .clone()
            .ok_or("No studio handle")?;
        let mut hover = Samples::default();
        for i in 0..20 {
            let row = glass.nav_node(i % 5).ok_or("No navigation row")?;
            let [a, b, c, d] = self.replay.window.tree().bounds(row)?.edges();
            let event = WindowEvent::PointerMoved {
                position: Point::new((a + c) * 0.5, (b + d) * 0.5),
                timestamp: self.replay.time + TICK / 2,
            };
            self.sample(&mut hover, Some(event))?;
            assert_eq!(glass.hovered_nav(), Some(i % 5));
        }
        hover.report("sidebar hover");
        hover.assert_retained();
        let toggle = self.replay.region("Clear glass")?;
        let [a, b, c, d] = self.replay.window.tree().bounds(toggle)?.edges();
        let mut transition = Samples::default();
        for pressed in [true, false] {
            let event = WindowEvent::PointerButton {
                position: Point::new((a + c) * 0.5, (b + d) * 0.5),
                pressed,
                button: PointerButton::Primary,
                timestamp: self.replay.time + TICK / 2,
            };
            self.sample(&mut transition, Some(event))?;
        }
        transition.report("switch down/up");
        let animation = self.frames("glass transition", 48)?;
        animation.assert_retained();
        assert!(animation.counts.animated > 0);
        assert!(glass.is_clear_glass() && glass.is_settled());
        self.replay.region("Blur σ · 16pt (Clear)")?;
        Ok(())
    }
}

#[test]
#[ignore = "run explicitly in release mode for the full offscreen GPU sweep"]
#[expect(
    clippy::print_stdout,
    reason = "Report the size of each sampled desktop"
)]
fn glass_performance_scroll_and_hover_at_2x() -> Result<()> {
    for (width, height) in [(1440, 920), (1728, 1035)] {
        println!("Desktop {width} × {height} @ 2x");
        let mut probe = Probe::new(width, height)?;
        let tree = probe.replay.window.tree();
        let limit = tree.scroll_max_offset(probe.viewport)?.y();
        println!(
            "Case 09 first top {:.2}pt, maximum scroll {limit:.3}pt",
            probe.y()?
        );
        probe.drift()?;
        probe.interact()?;
    }
    Ok(())
}
