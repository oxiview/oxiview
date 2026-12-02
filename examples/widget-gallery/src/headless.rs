use crate::{Gallery, Result, app_error, open, view};
use oxiview::desktop::{
    KeyCode, KeyModifiers, PhysicalSize, PointerButton, TextCommitKind, TextInputEdit,
    TextInputEvent, WindowEvent, WindowWake, WindowWaker,
};
use oxiview::headless::{
    HeadlessPlatform, PixelSize, render_headless_scene, run_headless_multi_window,
};
use oxiview::input::CheckedState;
use oxiview::style::AppearanceMode;
use oxiview::window::{Application, FrameKind, FrameTiming, PaintedScene, Scheduler};
use oxiview::{AppWindow, NodeId, Point, WindowAttributes};
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

#[cfg(test)]
mod checkbox;
#[cfg(test)]
mod hover;
#[cfg(test)]
mod pointer_cursor;
#[cfg(test)]
mod regression;

const TICK: Duration = Duration::from_millis(16);

#[expect(
    clippy::print_stdout,
    reason = "this command reports its results and errors to the terminal"
)]
pub(crate) fn render(directory: &Path) -> Result {
    fs::create_dir_all(directory)?;
    let directory = directory.to_path_buf();
    run_hosted(move |replay| {
        for (index, name) in ["light.png", "dark.png"].into_iter().enumerate() {
            replay.set_appearance(index)?;
            let image = replay.raster(view::WIDTH, view::HEIGHT, 1.)?;
            let path = directory.join(name);
            let output = BufWriter::new(File::create(&path)?);
            let mut png = png::Encoder::new(output, image.width(), image.height());
            png.set_color(png::ColorType::Rgba);
            png.set_depth(png::BitDepth::Eight);
            let mut writer = png.write_header()?;
            writer.write_image_data(image.pixels())?;
            writer.finish()?;
            println!("{}", path.canonicalize()?.display());
        }
        Ok(())
    })
}

pub(crate) fn exercise() -> Result {
    run_hosted(exercise_script)
}

#[expect(
    clippy::print_stdout,
    reason = "this command reports its results and errors to the terminal"
)]
fn exercise_script(replay: &mut Replay) -> Result {
    check_initial_row(replay)?;
    let field = replay
        .window
        .host()
        .controls
        .name
        .node()
        .ok_or("Missing text field")?;
    let apply = replay
        .window
        .host()
        .controls
        .apply
        .node()
        .ok_or("Missing primary button")?;
    let replacement = "Design Studio";
    check_appearance_and_edit(replay, field, apply, replacement)?;
    check_form_actions(replay, field, apply, replacement)?;
    check_scrollbar(replay)?;

    println!(
        "Headless gallery passed: keyboard focus, both appearances, text validation, row-number toggle, busy/finish/reset, and virtual scrolling."
    );
    Ok(())
}

fn check_initial_row(replay: &mut Replay) -> Result {
    let viewport = replay.window.viewport();
    replay.window.tree_mut().layout(viewport)?;
    let row = replay
        .window
        .host()
        .records
        .row_node(1)
        .ok_or("Missing first virtual row")?;
    let list = replay.window.host().nodes.viewport;
    let viewport_bounds = replay.window.tree().bounds(list)?;
    let row_bounds = replay.window.tree().bounds(row)?;
    let [left, top, right, bottom] = viewport_bounds.edges();
    let [row_left, row_top, row_right, row_bottom] = row_bounds.edges();
    let tolerance = 0.01;
    require(
        row_left >= left - tolerance
            && row_top >= top - tolerance
            && row_right <= right + tolerance
            && row_bottom <= bottom + tolerance
            && row_right > row_left
            && row_bottom > row_top,
        "The first virtual row did not lay out inside the viewport",
    )?;

    Ok(())
}

fn check_appearance_and_edit(
    replay: &mut Replay,
    field: NodeId,
    apply: NodeId,
    replacement: &str,
) -> Result {
    replay.key(KeyCode::Tab)?;
    replay.key(KeyCode::ArrowRight)?;
    require(
        replay.window.tree().appearance_mode() == AppearanceMode::Dark,
        "Arrow did not select Dark",
    )?;
    let dark = replay.window.host().controls.appearance.node(1);
    require(
        replay.window.tree().focused_node() == dark,
        "Focus did not follow the segment selection",
    )?;
    replay.key(KeyCode::ArrowLeft)?;
    require(
        replay.window.tree().appearance_mode() == AppearanceMode::Light,
        "Arrow did not select Light",
    )?;
    replay.key(KeyCode::Tab)?;
    require(
        replay.window.tree().focused_node() == Some(field),
        "Tab did not focus the workspace name",
    )?;

    replay.click(apply)?;
    require(
        replay.window.host().is_invalid() && replay.window.host().pending_name().is_none(),
        "An invalid workspace name was accepted",
    )?;
    let size = replay.window.viewport();
    let snapshot = replay
        .window
        .tree_mut()
        .focused_text_input_snapshot(size)?
        .ok_or("Missing editor session")?;
    replay.send(|timestamp| {
        WindowEvent::TextInput(TextInputEvent {
            session: snapshot.session,
            revision: snapshot.revision,
            sequence: snapshot.acknowledged + 1,
            timestamp,
            edit: TextInputEdit::Commit {
                range: 0..snapshot.text.len(),
                text: replacement.into(),
                kind: TextCommitKind::Typing,
            },
        })
    })?;
    require(
        !replay.window.host().is_invalid() && replay.value(field)? == replacement,
        "Committed input did not clear validation or update semantics",
    )?;

    Ok(())
}

fn check_form_actions(
    replay: &mut Replay,
    field: NodeId,
    apply: NodeId,
    replacement: &str,
) -> Result {
    let finish = replay
        .window
        .host()
        .controls
        .finish
        .node()
        .ok_or("Missing finish button")?;
    let reset = replay
        .window
        .host()
        .controls
        .reset
        .node()
        .ok_or("Missing reset button")?;
    let numbers = replay
        .window
        .host()
        .controls
        .numbers
        .node()
        .ok_or("Missing row-number toggle")?;
    replay.key(KeyCode::Tab)?;
    require(
        replay.window.tree().focused_node() == Some(numbers),
        "Tab did not focus the checkbox",
    )?;
    replay.key(KeyCode::Space)?;
    require(
        !replay.window.host().numbered()
            && replay.checked(numbers)? == Some(CheckedState::Unchecked),
        "Space did not toggle row numbers",
    )?;
    replay.key(KeyCode::Tab)?;
    require(
        replay.window.tree().focused_node() == Some(apply),
        "Tab did not focus Apply name",
    )?;
    let button_width = replay.window.tree().bounds(apply)?.size().width();
    replay.key(KeyCode::Enter)?;
    require(
        replay.busy(apply)? && replay.window.tree().interaction_state(apply)?.disabled,
        "Enter did not start the busy button and block activation",
    )?;
    require(
        (replay.window.tree().bounds(apply)?.size().width() - button_width).abs() < 0.01,
        "The busy button changed width",
    )?;
    replay.click(apply)?;
    require(
        replay.window.host().pending_name().as_deref() == Some(replacement),
        "Busy activation changed the pending name",
    )?;
    replay.click(finish)?;
    require(
        !replay.busy(apply)? && replay.window.host().pending_name().is_none(),
        "Finish did not clear the busy state",
    )?;
    replay.click(reset)?;
    require(
        replay.value(field)? == crate::DEFAULT_NAME,
        "Reset did not restore the default name",
    )?;

    Ok(())
}

fn check_scrollbar(replay: &mut Replay) -> Result {
    let scrollbar = replay
        .window
        .host()
        .controls
        .scrollbar
        .node()
        .ok_or("Missing scrollbar")?;

    replay.click(scrollbar)?;
    replay.key(KeyCode::End)?;
    require(
        replay.value(scrollbar)? == "100%"
            && replay
                .window
                .host()
                .records
                .row_node(view::COUNT as u64)
                .is_some(),
        "End did not scroll to the final virtual row",
    )?;
    require(
        replay.window.host().records.row_node(1).is_none(),
        "The first row stayed mounted outside the viewport",
    )?;
    let position = replay.center(replay.window.host().nodes.viewport)?;
    replay.send(|timestamp| WindowEvent::Wheel {
        position,
        delta_x: 0.,
        delta_y: -160.,
        timestamp,
    })?;
    require(
        replay.value(scrollbar)? != "100%",
        "Wheel scrolling did not move the scrollbar",
    )?;

    Ok(())
}

struct Replay {
    window: ManagedWindow,
    scheduler: Scheduler,
    time: Duration,
    waker: WindowWaker,
}

type ManagedWindow = oxiview::ManagedWindow<Gallery>;

impl Replay {
    fn new() -> Result<Self> {
        Ok(Self {
            window: open(true)?,
            scheduler: Scheduler::default(),
            time: Duration::ZERO,
            waker: WindowWaker::new(Arc::new(QuietWake)),
        })
    }

    fn set_appearance(&mut self, index: usize) -> Result {
        crate::select_appearance(&mut self.window, index)?;
        Ok(())
    }

    fn raster(
        &mut self,
        width: u32,
        height: u32,
        scale: f64,
    ) -> Result<oxiview::headless::RgbaImage> {
        let size = PhysicalSize {
            width: (f64::from(width) * scale).round() as u32,
            height: (f64::from(height) * scale).round() as u32,
        };
        // Sample the same frame events as the window so the thumb reaches its selected column.
        let deadline = self.time + Duration::from_secs(1);
        let frame = loop {
            self.send(|timestamp| WindowEvent::Frame {
                predicted_presentation_timestamp: timestamp,
                refresh_interval: TICK,
            })?;
            let frame = self.paint_at(self.time, size, scale)?;
            if !self.window.tree().frame_demand().style_animation {
                break frame;
            }
            require(self.time < deadline, "Gallery appearance did not settle")?;
        };
        Ok(render_headless_scene(
            &frame,
            PixelSize {
                width: size.width,
                height: size.height,
            },
        )?)
    }

    fn send(&mut self, build: impl FnOnce(Duration) -> WindowEvent) -> Result {
        self.time += TICK;
        self.dispatch(&build(self.time))
    }

    fn dispatch(&mut self, event: &WindowEvent) -> Result {
        self.window.event(event, &mut self.scheduler, &self.waker)?;
        Ok(())
    }

    fn paint_at(&mut self, at: Duration, size: PhysicalSize, scale: f64) -> Result<PaintedScene> {
        Ok(self.window.paint(timing(at), size, scale)?)
    }

    fn center(&self, id: NodeId) -> Result<Point> {
        let [left, top, right, bottom] = self.window.tree().bounds(id)?.edges();
        Ok(Point::new((left + right) / 2., (top + bottom) / 2.))
    }

    fn click(&mut self, id: NodeId) -> Result {
        let position = self.center(id)?;
        for pressed in [true, false] {
            self.send(|timestamp| WindowEvent::PointerButton {
                position,
                button: PointerButton::Primary,
                pressed,
                timestamp,
            })?;
        }
        Ok(())
    }

    fn key(&mut self, code: KeyCode) -> Result {
        for pressed in [true, false] {
            self.send(|timestamp| WindowEvent::Key {
                code,
                logical: code.us_logical_key(),
                modifiers: KeyModifiers::default(),
                pressed,
                repeat: false,
                timestamp,
            })?;
        }
        Ok(())
    }

    fn value(&self, id: NodeId) -> Result<&str> {
        Ok(&self
            .window
            .tree()
            .semantics(id)?
            .ok_or("Missing control semantics")?
            .value)
    }

    fn checked(&self, id: NodeId) -> Result<Option<CheckedState>> {
        Ok(self
            .window
            .tree()
            .semantics(id)?
            .ok_or("Missing control semantics")?
            .checked)
    }

    fn busy(&self, id: NodeId) -> Result<bool> {
        Ok(self
            .window
            .tree()
            .semantics(id)?
            .ok_or("Missing control semantics")?
            .busy)
    }
}

struct QuietWake;

impl WindowWake for QuietWake {
    fn wake(&self) -> std::result::Result<(), oxiview::desktop::Error> {
        Ok(())
    }
}

fn require(condition: bool, message: &'static str) -> Result {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

fn timing(at: Duration) -> FrameTiming {
    FrameTiming {
        predicted_presentation_timestamp: at,
        refresh_interval: TICK,
        kind: FrameKind::Vsync,
    }
}

fn attributes() -> WindowAttributes {
    WindowAttributes {
        title: "Widget Gallery".into(),
        logical_size: view::SIZE,
        resize_timeout: Duration::from_millis(250),
    }
}

fn run_hosted(script: impl FnOnce(&mut Replay) -> Result + Send + 'static) -> Result {
    let (script_tx, script_rx) = mpsc::channel();
    let (started_tx, started_rx) = mpsc::channel::<()>();
    let (done_tx, done_rx) = mpsc::channel();
    let (platform, driver) = HeadlessPlatform::new(TICK)?;
    let closer = driver;
    let run = run_headless_multi_window(
        platform,
        vec![AppWindow::try_new(attributes(), move |_context| {
            let mut pending = Some(script_tx);
            let mut replay = match Replay::new() {
                Ok(replay) => replay,
                Err(error) => {
                    if let Some(pending) = pending.take() {
                        let _ = pending.send(Err(error));
                    }
                    return Err(app_error("gallery failed to open"));
                }
            };
            let outcome = script(&mut replay);
            if let Some(pending) = pending.take() {
                let _ = pending.send(outcome);
            }
            Ok(HostedRun {
                window: replay.window,
                started: Some(started_tx),
            })
        })],
        move |_context, outputs| {
            let Some((id, _)) = outputs.first().cloned() else {
                return Err(oxiview::desktop::Error::OperationFailed(
                    "missing gallery window".into(),
                ));
            };
            thread::spawn(move || {
                let outcome = script_rx
                    .recv()
                    .unwrap_or_else(|_| Err("gallery script dropped".into()));
                let started = started_rx.recv_timeout(Duration::from_secs(5)).is_ok();
                let close = closer.request_user_close(id);
                let _ = done_tx.send((outcome, started, close));
            });
            Ok(())
        },
    );
    let report = done_rx
        .recv()
        .map_err(|_| "gallery runner dropped the result")?;
    run?;
    let (outcome, started, close) = report;
    if !started {
        return Err("gallery window did not start".into());
    }
    close?;
    outcome
}

struct HostedRun {
    window: ManagedWindow,
    started: Option<mpsc::Sender<()>>,
}

impl Application for HostedRun {
    fn initialize_preferences(
        &mut self,
        preferences: oxiview::desktop::SystemPreferences,
    ) -> std::result::Result<(), oxiview::window::Error> {
        self.window.initialize_preferences(preferences)
    }

    fn event(
        &mut self,
        event: &WindowEvent,
        scheduler: &mut Scheduler,
        waker: &WindowWaker,
    ) -> std::result::Result<(), oxiview::window::Error> {
        self.window.event(event, scheduler, waker)?;
        if let Some(started) = self.started.take() {
            let _ = started.send(());
        }
        Ok(())
    }

    fn paint(
        &mut self,
        timing: FrameTiming,
        size: PhysicalSize,
        scale: f64,
    ) -> std::result::Result<PaintedScene, oxiview::window::Error> {
        self.window.paint(timing, size, scale)
    }

    fn flush_platform(
        &mut self,
        commands: &mut Vec<oxiview::desktop::PlatformCommand>,
    ) -> std::result::Result<(), oxiview::window::Error> {
        self.window.flush_platform(commands)
    }

    fn should_close(&mut self) -> bool {
        self.window.should_close()
    }

    fn frame_submitted(&mut self, frame: oxiview::window::FrameSubmission) {
        self.window.frame_submitted(frame);
    }
}

#[test]
fn gallery_behaves_headlessly() -> Result {
    exercise()
}
