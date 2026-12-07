//! Runs the AppKit loop on the main thread and phase-swept sampling on a worker.
use super::{
    distribution::{Distribution, Sample, summarize},
    scene::{Frame, LatencyScene},
};
use oxiview_base::{Point, Size};
use oxiview_platform::WindowAttributes;
use oxiview_platform_macos::{MacOsControl, MacOsPlatform};
use oxiview_window::FrameKind;
use serde::Serialize;
use std::{
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Serialize)]
pub(super) struct Report {
    policy: &'static str,
    samples: u32,
    refresh_interval_ms: f64,
    compositor_offset_ms: f64,
    windowed: Distribution,
    fullscreen: Distribution,
    fullscreen_vs_windowed_p95_ms: f64,
    pixel_gate: &'static str,
    pub pass: bool,
}

pub(super) fn run(count: u32) -> Result<Report, String> {
    let platform = MacOsPlatform::default().with_diagnostics();
    let control = platform.control();
    let observer = control.clone();
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        let probe = Probe {
            control: observer,
            frames: rx,
        };
        let result = probe.measure(count);
        probe.control.request_exit().map_err(|e| e.to_string())?;
        result
    });
    let window = oxiview_app::run_macos_with_display_sync(
        platform,
        WindowAttributes {
            title: "Compositing Lab — Fullscreen latency".into(),
            logical_size: Size::new(640.0, 420.0),
            resize_timeout: Duration::from_millis(250),
        },
        move || Ok(LatencyScene::new(control, tx)),
    );
    let report = worker
        .join()
        .map_err(|_| "latency measurement thread panicked")?;
    window.map_err(|e| e.to_string())?;
    report
}

struct Probe {
    control: MacOsControl,
    frames: Receiver<Frame>,
}

impl Probe {
    fn measure(&self, count: u32) -> Result<Report, String> {
        self.wait_frame("initial submission", Duration::from_secs(10), |_| true)?;
        thread::sleep(Duration::from_secs(1));
        self.drain()?;
        let (warmup, _) = self.sample("windowed warm-up", Point::new(40.0, 40.0), false)?;
        let interval = warmup.submission.timing.refresh_interval;
        let windowed = self.stage("windowed sample", warmup, count, interval)?;
        self.drain()?;
        self.control
            .diagnostic_toggle_fullscreen()
            .map_err(|e| e.to_string())?;
        // Wait for AppKit's fullscreen Space transition and layer reparenting to settle
        // before sampling or issuing the reverse toggle.
        self.wait_frame("fullscreen entry", TIMEOUT, |f| f.fullscreen)?;
        thread::sleep(Duration::from_secs(2));
        self.drain()?;
        let fullscreen = self.fullscreen(count, interval);
        let compositor_offset_ms = self.control.diagnostic_compositor_offset() * 1000.0;
        // Restore the Space even if a sample timed out or Metal discarded its drawable.
        let restored = self.restore();
        let fullscreen = fullscreen?;
        restored?;
        Ok(Report {
            policy: "continuous_window",
            samples: count,
            refresh_interval_ms: interval.as_secs_f64() * 1000.0,
            compositor_offset_ms,
            fullscreen_vs_windowed_p95_ms: fullscreen.p95_ms - windowed.p95_ms,
            pass: windowed.pass && fullscreen.pass,
            fullscreen,
            windowed,
            pixel_gate: "requires human-recorded baseline; checked by xtask bench",
        })
    }

    fn fullscreen(&self, count: u32, interval: Duration) -> Result<Distribution, String> {
        let frame = self.wait_frame("fullscreen steady vsync", TIMEOUT, |f| {
            f.fullscreen
                && f.submission.timing.kind == FrameKind::Vsync
                && f.submission.latency.is_none()
        })?;
        self.displayed(frame.drawable)?;
        self.stage("fullscreen sample", frame, count, interval)
    }

    fn restore(&self) -> Result<(), String> {
        for _ in self.frames.try_iter() {}
        self.control
            .diagnostic_toggle_fullscreen()
            .map_err(|e| e.to_string())?;
        self.wait_frame("window restore", TIMEOUT, |f| !f.fullscreen)
            .map(|_| ())
    }

    fn drain(&self) -> Result<(), String> {
        for _ in self.frames.try_iter() {}
        self.control
            .diagnostic_presented_drawables()
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn wait_frame(
        &self,
        stage: &str,
        timeout: Duration,
        matches: impl Fn(&Frame) -> bool,
    ) -> Result<Frame, String> {
        let deadline = Instant::now() + timeout;
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            let frame = self
                .frames
                .recv_timeout(remaining)
                .map_err(|e| format!("waiting for {stage}: {e}"))?;
            if matches(&frame) {
                return Ok(frame);
            }
        }
        Err(format!("timed out waiting for {stage}"))
    }

    fn displayed(&self, drawable: u64) -> Result<Duration, String> {
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            for (id, time) in self
                .control
                .diagnostic_presented_drawables()
                .map_err(|e| e.to_string())?
            {
                if id == drawable {
                    if !time.is_finite() || time <= 0.0 {
                        return Err(format!(
                            "MTLDrawable {id} reported invalid presentedTime {time}"
                        ));
                    }
                    return Duration::try_from_secs_f64(time).map_err(|e| e.to_string());
                }
            }
            thread::sleep(Duration::from_millis(1));
        }
        Err(format!(
            "no MTLDrawable.presentedTime for drawable {drawable} within 5s"
        ))
    }

    fn sample(
        &self,
        stage: &str,
        point: Point,
        fullscreen: bool,
    ) -> Result<(Frame, Sample), String> {
        let capture = self
            .control
            .diagnostic_post_pointer(point)
            .map_err(|e| e.to_string())?;
        let frame = self.wait_frame(stage, TIMEOUT, |f| {
            f.fullscreen == fullscreen
                && f.pointer == point
                && f.submission
                    .latency
                    .is_some_and(|r| r.input_capture_timestamp == capture)
        })?;
        let pixel = self
            .displayed(frame.drawable)?
            .checked_sub(capture)
            .ok_or("presentation precedes capture")?;
        let submit = frame
            .submission
            .latency
            .and_then(|r| r.submit_latency())
            .ok_or("submission precedes capture")?;
        let paint_submit = frame
            .submission
            .submission_timestamp
            .checked_sub(frame.paint_started)
            .ok_or("submission precedes paint")?;
        Ok((
            frame,
            Sample {
                pixel,
                submit,
                paint_submit,
            },
        ))
    }

    fn stage(
        &self,
        stage: &str,
        mut last: Frame,
        count: u32,
        reference: Duration,
    ) -> Result<Distribution, String> {
        let fullscreen = last.fullscreen;
        check_display(&last, fullscreen, reference)?;
        let mut samples = Vec::with_capacity(count as usize);
        for i in 0..count {
            // Continuous rendering may have produced newer slots while waiting for scanout.
            if let Some(latest) = self
                .frames
                .try_iter()
                .filter(|f| f.submission.timing.kind == FrameKind::Vsync)
                .last()
            {
                last = latest;
            }
            check_display(&last, fullscreen, reference)?;
            let interval = last.submission.timing.refresh_interval;
            let phase = f64::from((i * 7) % 20) / 20.0;
            let elapsed = self.control.diagnostic_now().saturating_sub(last.slot);
            let cycles = elapsed.as_secs_f64() / interval.as_secs_f64();
            let target = last.slot + interval.mul_f64(cycles.floor() + 2.0 + phase);
            thread::sleep(target.saturating_sub(self.control.diagnostic_now()));
            let point = Point::new(
                100.0 + f64::from(i % 400),
                if fullscreen { 200.0 } else { 100.0 },
            );
            let (frame, sample) = self.sample(stage, point, fullscreen)?;
            check_display(&frame, fullscreen, reference)?;
            last = frame;
            samples.push(sample);
        }
        summarize(&samples, reference)
    }
}

fn check_display(frame: &Frame, fullscreen: bool, reference: Duration) -> Result<(), String> {
    let interval = frame.submission.timing.refresh_interval;
    if reference.is_zero()
        || interval.abs_diff(reference).as_secs_f64() > reference.as_secs_f64() * 0.001
        || frame.slot.is_zero()
        || frame.fullscreen != fullscreen
        || frame.submission.timing.kind != FrameKind::Vsync
    {
        return Err(
            "display mode, slot or refresh interval changed during latency measurement".into(),
        );
    }
    Ok(())
}
