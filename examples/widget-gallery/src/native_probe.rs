//! Opt-in macOS smoke for the Gallery's normal window and presenter.

use super::{AppResult, Gallery, Result, app_error, view};
use oxiview::desktop::{PhysicalSize, WindowEvent};
use oxiview::window::FrameSubmission;
use oxiview::{Point, Size, UiTree, WindowAttributes};
use oxiview_platform_macos::{MacOsControl, MacOsPlatform};
use std::{
    cell::Cell,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(12);
const SETTLE: Duration = Duration::from_millis(400);
const IDLE: Duration = Duration::from_secs(2);

enum Observation {
    Resized(PhysicalSize),
    Pointer {
        time: Duration,
        position: Point,
        hovered: bool,
        center: Point,
    },
    Submitted {
        hover: Option<Duration>,
        at: Duration,
        drawable: u64,
    },
}

pub(super) struct Observer {
    send: Sender<Observation>,
    control: MacOsControl,
    hover_input: Cell<Option<Duration>>,
}

impl Observer {
    pub(super) fn record(
        &self,
        gallery: &Gallery,
        tree: &UiTree,
        event: &WindowEvent,
    ) -> AppResult {
        let observation = match event {
            WindowEvent::Resized { physical_size, .. } => Observation::Resized(*physical_size),
            WindowEvent::PointerMoved {
                position,
                timestamp,
            } => {
                let reset = gallery
                    .controls
                    .reset
                    .node()
                    .ok_or_else(|| app_error("Reset button is missing"))?;
                let [x0, y0, x1, y1] = tree.bounds(reset)?.edges();
                let hovered = tree.interaction_state(reset)?.hovered;
                self.hover_input.set(hovered.then_some(*timestamp));
                Observation::Pointer {
                    time: *timestamp,
                    position: *position,
                    hovered,
                    center: Point::new(x0.midpoint(x1), y0.midpoint(y1)),
                }
            }
            _ => return Ok(()),
        };
        let _ = self.send.send(observation);
        Ok(())
    }

    pub(super) fn record_submission(&self, frame: FrameSubmission) {
        // Paint and submission finish on this worker before it handles another input.
        let _ = self.send.send(Observation::Submitted {
            hover: self.hover_input.get(),
            at: frame.submission_timestamp,
            drawable: self.control.diagnostic_acquired_drawable(),
        });
    }
}

pub(super) fn run() -> Result {
    let deadline = Instant::now() + LIMIT;
    let (_stop, stopped) = mpsc::channel::<()>();
    let _watchdog = thread::Builder::new().spawn(move || {
        if stopped.recv_timeout(remaining(deadline)) == Err(RecvTimeoutError::Timeout) {
            std::process::exit(124);
        }
    })?;
    let platform = MacOsPlatform::default().with_presentation_diagnostics();
    let control = platform.control();
    let (send, events) = mpsc::channel();
    let observer = Observer {
        send,
        control: control.clone(),
        hover_input: Cell::new(None),
    };
    let driver = thread::Builder::new().spawn(move || -> Result {
        let probe = Probe {
            control: &control,
            events,
            deadline: deadline - Duration::from_secs(1),
        };
        let result = probe.exercise();
        let exit = control.request_exit();
        result?;
        exit?;
        Ok(())
    })?;

    let application = oxiview::run_hosted(
        WindowAttributes {
            title: "Widget Gallery".into(),
            logical_size: view::SIZE,
            resize_timeout: std::time::Duration::from_millis(250),
        },
        move |_, tree| {
            let mut gallery = Gallery::mount(tree, false)?;
            gallery.native_observer = Some(observer);
            Ok(gallery)
        },
    );
    let observed = driver.join().map_err(|_| "Gallery smoke driver panicked");
    application?;
    observed??;
    println!("Gallery native smoke passed.");
    Ok(())
}

struct Probe<'a> {
    control: &'a MacOsControl,
    events: Receiver<Observation>,
    deadline: Instant,
}

impl Probe<'_> {
    fn wait<T>(&self, phase: &str, select: impl Fn(Observation) -> Option<T>) -> Result<T> {
        std::iter::from_fn(|| self.events.recv_timeout(remaining(self.deadline)).ok())
            .find_map(select)
            .ok_or_else(|| format!("Gallery stopped or timed out waiting for {phase}").into())
    }

    fn resized(&self, expected: Option<PhysicalSize>) -> Result {
        self.wait("resize event", |event| match event {
            Observation::Resized(size) => {
                expected.is_none_or(|target| target == size).then_some(())
            }
            _ => None,
        })
    }

    fn pointer(&self, point: Point, expected: bool) -> Result<(Duration, Point)> {
        let capture = self.control.diagnostic_post_pointer(point)?;
        let (position, hovered, center) =
            self.wait("AppKit pointer delivery", |event| match event {
                Observation::Pointer {
                    time,
                    position,
                    hovered,
                    center,
                } if capture == time => Some((position, hovered, center)),
                _ => None,
            })?;
        if hovered != expected {
            return Err(format!("Unexpected Reset hover {hovered} at {position:?} (requested {point:?}, button center {center:?})").into());
        }
        Ok((capture, center))
    }

    fn hover(&self, phase: &str) -> Result {
        // AppKit can deliver more geometry changes while the window opens.
        thread::sleep(SETTLE);
        let (_, point) = self.pointer(Point::new(8., 80.), false)?;
        thread::sleep(SETTLE);
        self.control.diagnostic_presented_drawables()?;
        let (capture, _) = self.pointer(point, true)?;
        let capture_seconds = capture.as_secs_f64();
        let mut submissions = Vec::new();
        let mut presented_drawables = Vec::new();
        let mut zero = 0;
        let displayed_by = self.deadline.min(Instant::now() + Duration::from_secs(2));
        // Metal can present while the window worker is still returning from present.
        while Instant::now() < displayed_by {
            let wait = remaining(displayed_by).min(Duration::from_millis(16));
            match self.events.recv_timeout(wait) {
                Ok(Observation::Submitted {
                    hover: Some(input),
                    at,
                    drawable,
                }) if input == capture => {
                    let latency = at.checked_sub(capture).ok_or_else(|| {
                        format!("Gallery {phase} hover submission predates its AppKit capture")
                    })?;
                    submissions.push((drawable, latency));
                }
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            for (drawable, presented) in self.control.diagnostic_presented_drawables()? {
                if presented == 0.0 {
                    zero += 1;
                } else if presented.is_finite() && presented > capture_seconds {
                    presented_drawables.push((drawable, presented));
                }
            }
            if let Some((drawable, latency, presented)) =
                submissions.iter().find_map(|(id, latency)| {
                    presented_drawables
                        .iter()
                        .find(|(drawable, _)| drawable == id)
                        .map(|(_, presented)| (id, latency, presented))
                })
            {
                println!(
                    "Gallery {phase} Reset hover captured at {capture_seconds:.6}, submitted after {latency:.2?}, drawable {drawable} presented at {presented:.6}"
                );
                return Ok(());
            }
        }
        Err(format!(
            "Gallery {phase} Reset hover at {capture_seconds:.6} timed out (submissions {submissions:?}, presentations {presented_drawables:?}, {zero} undisplayed callbacks)"
        )
        .into())
    }

    fn exercise(&self) -> Result {
        self.resized(None)?;
        self.hover("initial")?;
        thread::sleep(SETTLE);
        self.events.try_iter().for_each(drop);
        self.control.diagnostic_presented_drawables()?;
        let frames = self.control.frame_events()?;
        let cpu_before = self.control.diagnostic_cpu_time()?;
        let start = Instant::now();
        thread::sleep(IDLE);
        let wall = start.elapsed();
        let cpu = self
            .control
            .diagnostic_cpu_time()?
            .checked_sub(cpu_before)
            .ok_or("Gallery process CPU time moved backwards")?;
        let events = self.control.frame_events()? - frames;
        let submissions = self
            .events
            .try_iter()
            .filter(|observation| matches!(observation, Observation::Submitted { .. }))
            .count();
        let callbacks = self.control.diagnostic_presented_drawables()?.len();
        let percent = 100. * cpu.as_secs_f64() / wall.as_secs_f64();
        println!(
            "Gallery idle {wall:.2?}, {percent:.3}% CPU, {events} frame events, {submissions} submissions, {callbacks} callbacks"
        );
        if events != 0 || submissions != 0 || callbacks != 0 {
            return Err("Gallery produced frame work while idle".into());
        }

        let size = self.control.diagnostic_move_and_resize(
            Point::new(24., -16.),
            Size::new(view::SIZE.width() - 48., view::SIZE.height() - 32.),
            self.deadline,
        )?;
        println!("Gallery AppKit moved and resized to {size:?}");
        self.resized(Some(size))?;
        self.hover("resized")?;
        thread::sleep(SETTLE);
        Ok(())
    }
}

fn remaining(deadline: Instant) -> Duration {
    deadline.saturating_duration_since(Instant::now())
}
