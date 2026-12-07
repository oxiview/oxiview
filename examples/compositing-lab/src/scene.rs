//! Continuous GPU workload and submission observations on the window thread.
use oxiview_base::{Affine, Color, CornerRadii, Point, Rect};
use oxiview_platform::{FramePolicy, PhysicalSize, WindowEvent, WindowWaker};
use oxiview_platform_macos::MacOsControl;
use oxiview_scene::{Brush, NodeKind, Primitive, Scene};
use oxiview_window::{Application, Error, FrameSubmission, FrameTiming, PaintedScene, Scheduler};
use std::{sync::mpsc::Sender, time::Duration};

pub(super) struct Frame {
    pub fullscreen: bool,
    pub pointer: Point,
    pub drawable: u64,
    pub slot: Duration,
    pub paint_started: Duration,
    pub submission: FrameSubmission,
}

pub(super) struct LatencyScene {
    control: MacOsControl,
    frames: Sender<Frame>,
    fullscreen: bool,
    pointer: Point,
    paint_started: Duration,
    tick: u32,
}

impl LatencyScene {
    pub(super) fn new(control: MacOsControl, frames: Sender<Frame>) -> Self {
        Self {
            control,
            frames,
            pointer: Point::new(0.0, 0.0),
            fullscreen: false,
            paint_started: Duration::ZERO,
            tick: 0,
        }
    }
}

impl Application for LatencyScene {
    fn event(
        &mut self,
        event: &WindowEvent,
        scheduler: &mut Scheduler,
        _: &WindowWaker,
    ) -> Result<(), Error> {
        match event {
            WindowEvent::Resized { display_sync, .. } => {
                self.fullscreen = *display_sync;
                scheduler.set_frame_policy(FramePolicy::ContinuousWindow);
            }
            WindowEvent::PointerMoved { position, .. } if *position != self.pointer => {
                self.pointer = *position;
                scheduler.invalidate();
            }
            _ => {}
        }
        Ok(())
    }

    fn paint(
        &mut self,
        _: FrameTiming,
        size: PhysicalSize,
        scale: f64,
    ) -> Result<PaintedScene, Error> {
        self.paint_started = self.control.diagnostic_now();
        self.tick = self.tick.wrapping_add(1);
        render(size, scale, self.tick, self.pointer).map_err(|e| Error::Application(e.to_string()))
    }

    fn frame_submitted(&mut self, submission: FrameSubmission) {
        let _ = self.frames.send(Frame {
            fullscreen: self.fullscreen,
            pointer: self.pointer,
            drawable: self.control.diagnostic_acquired_drawable(),
            slot: self.control.diagnostic_acquired_slot(),
            paint_started: self.paint_started,
            submission,
        });
    }
}

fn render(
    size: PhysicalSize,
    scale: f64,
    tick: u32,
    pointer: Point,
) -> Result<PaintedScene, oxiview_scene::Error> {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Transform(Affine::IDENTITY))?;
    let width = f64::from(size.width);
    let height = f64::from(size.height);
    let sweep = f64::from(tick % size.width.max(1));
    let (x, y) = (pointer.x() * scale, pointer.y() * scale);
    let arm = 10.0 * scale;
    let background = Color::from_rgba8(17, 26, 39, 255);
    let accent = Color::from_rgba8(48, 180, 179, 255);
    let reticle = Color::from_rgba8(255, 244, 214, 255);
    for (index, (rect, color)) in [
        (Rect::new(0.0, 0.0, width, height), background),
        (Rect::new(sweep, 0.0, sweep + 4.0 * scale, height), accent),
        (Rect::new(x - arm, y - scale, x + arm, y + scale), reticle),
        (Rect::new(x - scale, y - arm, x + scale, y + arm), reticle),
    ]
    .into_iter()
    .enumerate()
    {
        scene.insert(
            Some(root),
            index,
            NodeKind::Draw(Primitive::Fill(
                rect,
                CornerRadii::uniform(0.0),
                Brush::Solid(color),
            )),
        )?;
    }
    Ok(PaintedScene {
        scene,
        root,
        native_views: Default::default(),
        underlay: None,
    })
}
