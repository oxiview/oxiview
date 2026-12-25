//! Deterministic headless replay (`--headless`) and offscreen PNG export (`--render <dir>`).

use crate::Result;
use crate::app::{Host, SIZE};
use oxiview::desktop::{
    KeyCode, KeyModifiers, PhysicalSize, TextCommitKind, TextInputEdit, TextInputEvent,
    WindowEvent, WindowWake, WindowWaker,
};
use oxiview::luminous::LuminousAppearance;
use oxiview::style::AppearanceMode;
use oxiview::window::{Application, FrameKind, FrameTiming, PaintedScene, Scheduler};
use oxiview::{FramePolicy, ManagedWindow, NodeId, PixelSize, Point, UiTree};
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const STEP: Duration = Duration::from_millis(16);
const RENDER_WIDTH: u32 = 1440;
const RENDER_HEIGHT: u32 = 920;

struct QuietWake;
impl WindowWake for QuietWake {
    fn wake(&self) -> std::result::Result<(), oxiview::desktop::Error> {
        Ok(())
    }
}

struct Replay {
    window: ManagedWindow<Host>,
    scheduler: Scheduler,
    waker: WindowWaker,
    time: Duration,
}

impl Replay {
    fn new(deterministic: bool) -> Result<Self> {
        let mut tree = UiTree::new()?;
        let host = Host::mount(None, &mut tree, deterministic)?;
        let mut replay = Self {
            window: ManagedWindow::new(tree, SIZE, host),
            scheduler: Scheduler::default(),
            waker: WindowWaker::new(Arc::new(QuietWake)),
            time: Duration::ZERO,
        };
        replay.frame()?;
        Ok(replay)
    }

    fn send(&mut self, event: WindowEvent) -> Result<()> {
        self.time += STEP;
        self.window
            .event(&event, &mut self.scheduler, &self.waker)?;
        Ok(())
    }

    fn frame(&mut self) -> Result<()> {
        self.scheduler.frame();
        self.send(WindowEvent::Frame {
            predicted_presentation_timestamp: self.time + STEP,
            refresh_interval: STEP,
        })?;
        self.window.tree_mut().layout(SIZE)?;
        Ok(())
    }

    fn advance_frames(&mut self, count: usize) -> Result<()> {
        for _ in 0..count {
            self.frame()?;
        }
        Ok(())
    }

    fn paint(&mut self) -> Result<PaintedScene> {
        self.frame()?;
        let timing = FrameTiming {
            predicted_presentation_timestamp: self.time,
            refresh_interval: STEP,
            kind: FrameKind::Vsync,
        };
        let scene = self.window.paint(
            timing,
            PhysicalSize {
                width: RENDER_WIDTH,
                height: RENDER_HEIGHT,
            },
            1.0,
        )?;
        self.scheduler.produced(timing, self.time);
        self.scheduler
            .set_ui_frame_demand(self.window.tree().frame_demand());
        self.window
            .frame_submitted(oxiview::window::FrameSubmission {
                timing,
                submission_timestamp: self.time,
                latency: None,
            });
        Ok(scene)
    }

    fn key(&mut self, code: KeyCode, modifiers: KeyModifiers) -> Result<()> {
        for pressed in [true, false] {
            self.send(WindowEvent::Key {
                code,
                logical: code.us_logical_key(),
                modifiers,
                pressed,
                repeat: false,
                timestamp: self.time + STEP,
            })?;
        }
        self.frame()
    }

    fn text_input(&mut self, value: &str) -> Result<()> {
        let Some(snapshot) = self.window.tree_mut().focused_text_input_snapshot(SIZE)? else {
            return Ok(());
        };
        self.send(WindowEvent::TextInput(TextInputEvent {
            session: snapshot.session,
            revision: snapshot.revision,
            sequence: snapshot.acknowledged + 1,
            timestamp: self.time + STEP,
            edit: TextInputEdit::Commit {
                range: 0..snapshot.text.len(),
                text: value.into(),
                kind: TextCommitKind::Typing,
            },
        }))?;
        self.frame()
    }

    fn find_scroll_viewport(&self, label: &str) -> Result<Option<NodeId>> {
        let tree = self.window.tree();
        let mut stack = vec![tree.root()];
        while let Some(id) = stack.pop() {
            if tree.semantics(id)?.is_some_and(|s| s.label == label)
                && let Some(&viewport) = tree.children(id)?.first()
            {
                return Ok(Some(viewport));
            }
            stack.extend(tree.children(id)?.iter().rev());
        }
        Ok(None)
    }
}

/// Deterministically exercises entrance choreography, power settlement, OKLCH hue shifts,
/// Dark/Light appearances, Reduce Motion, category filters, FLIP morph, `⌘K`, and Views ②/③.
///
/// # Errors
/// Reports the first failed behavioral or frame-demand invariant.
pub fn exercise() -> Result<()> {
    let mut r = Replay::new(false).map_err(|e| format!("step 0 mount: {e}"))?;
    // 1. Entrance choreography in live stream mode.
    let _ = r
        .paint()
        .map_err(|e| format!("step 1 entrance paint: {e}"))?;
    if r.window.tree().frame_policy() != FramePolicy::ContinuousWindow {
        return Err("Expected ContinuousWindow frame policy in live stream mode".into());
    }

    // 2. Switch to 0.0 FPS settled power mode and assert zero frame demand after settling.
    r.window.host().state.live_stream.set(false)?;
    for _ in 0..5 {
        r.time += Duration::from_secs(1);
        let _ = r.paint().map_err(|e| format!("step 2 settle paint: {e}"))?;
    }
    r.frame()?;
    let _ = r.paint().map_err(|e| format!("step 2 final paint: {e}"))?;
    if r.window.tree().frame_policy() != FramePolicy::OnDemand {
        return Err("Expected OnDemand frame policy in settled power mode".into());
    }
    let demand = r.window.tree().frame_demand();
    let sched = r.scheduler.schedule();
    if demand.needs_frame() || sched.request_frame {
        return Err(format!(
            "Expected zero frame demand after settling in 0.0 FPS mode (demand={demand:?}, sched={sched:?})"
        )
        .into());
    }

    // 3. OKLCH accent hue shift & odometer burst.
    r.window.host().state.accent_hue.set(286.0)?;
    r.window.host().state.jitter_odometers();
    r.advance_frames(3)
        .map_err(|e| format!("step 3 hue1: {e}"))?;
    r.window.host().state.accent_hue.set(192.0)?;
    r.frame().map_err(|e| format!("step 3 hue2: {e}"))?;

    // 4. Live Dark <-> Light appearance toggle.
    r.window
        .host()
        .state
        .appearance
        .set(LuminousAppearance::PorcelainLight)?;
    r.frame().map_err(|e| format!("step 4 light: {e}"))?;
    if r.window.tree().appearance_mode() != AppearanceMode::Light {
        return Err("PorcelainLight did not activate AppearanceMode::Light".into());
    }
    r.window
        .host()
        .state
        .appearance
        .set(LuminousAppearance::ObsidianDark)?;
    r.frame().map_err(|e| format!("step 4 dark: {e}"))?;
    if r.window.tree().appearance_mode() != AppearanceMode::Dark {
        return Err("ObsidianDark did not restore AppearanceMode::Dark".into());
    }

    // 5. Reduce Motion toggle.
    r.window.host().state.reduced_motion.set(true)?;
    r.frame().map_err(|e| format!("step 5 rm on: {e}"))?;
    if !r.window.tree().reduced_motion() {
        return Err("Reduce Motion toggle did not enable reduced_motion".into());
    }
    r.window.host().state.reduced_motion.set(false)?;
    r.frame().map_err(|e| format!("step 5 rm off: {e}"))?;

    // 6. Category filter switches across the 8-case primitive matrix.
    for filter in [1usize, 2, 3, 0] {
        r.window.host().state.matrix_filter.set(filter)?;
        r.frame()
            .map_err(|e| format!("step 6 filter {filter}: {e}"))?;
    }

    exercise_overlays_and_views(&mut r)
}

fn exercise_overlays_and_views(r: &mut Replay) -> Result<()> {
    // 7. FLIP morph dialog open & ESC dismiss.
    r.window
        .host()
        .state
        .open_flip("bento-telemetry", "100k LTTB Telemetry Inspector");
    r.advance_frames(2)
        .map_err(|e| format!("step 7 flip open: {e}"))?;
    if !r.window.host().state.flip_open.get()? {
        return Err("FLIP morph dialog did not open".into());
    }
    r.key(KeyCode::Escape, KeyModifiers::default())
        .map_err(|e| format!("step 7 flip esc: {e}"))?;
    r.advance_frames(12)
        .map_err(|e| format!("step 7 flip exit: {e}"))?;
    if r.window.host().state.flip_open.get()? {
        return Err("ESC did not dismiss FLIP morph dialog".into());
    }

    // 8. Command Palette (⌘K) open, filter, 0ms arrow navigation, and ESC dismiss.
    r.key(
        KeyCode::KeyK,
        KeyModifiers {
            meta: cfg!(target_os = "macos"),
            control: !cfg!(target_os = "macos"),
            ..Default::default()
        },
    )
    .map_err(|e| format!("step 8 cmd-k: {e}"))?;
    if !r.window.host().state.palette_open.get()? {
        return Err("⌘K shortcut did not open OpticalCommandPalette".into());
    }
    r.text_input("View")
        .map_err(|e| format!("step 8 input: {e}"))?;
    r.key(KeyCode::ArrowDown, KeyModifiers::default())
        .map_err(|e| format!("step 8 down: {e}"))?;
    r.key(KeyCode::Escape, KeyModifiers::default())
        .map_err(|e| format!("step 8 esc: {e}"))?;
    if r.window.host().state.palette_open.get()? {
        return Err("ESC did not close OpticalCommandPalette".into());
    }

    // 9. Views ② (3-Screen Gallery) and ③ (Before/After Split Comparison).
    r.window.host().state.active_view.set(1)?;
    for screen in [0usize, 1, 2] {
        r.window.host().state.gallery_screen.set(screen)?;
        r.frame()
            .map_err(|e| format!("step 9 gallery {screen}: {e}"))?;
    }
    r.window.host().state.active_view.set(2)?;
    for split in [25.0, 75.0, 52.0] {
        r.window.host().state.split_ratio.set(split)?;
        r.frame()
            .map_err(|e| format!("step 9 compare {split}: {e}"))?;
    }

    // 10. View ④ (Clear Glass Studio): toggle Clear glass OFF -> ON, Focus mode, and assert 0.0 FPS settle.
    r.window.host().state.active_view.set(3)?;
    r.advance_frames(3)
        .map_err(|e| format!("step 10 glass mount: {e}"))?;
    let glass = r
        .window
        .host()
        .state
        .handles
        .clear_glass
        .borrow()
        .clone()
        .ok_or("ClearGlassStudioHandle was not mounted on View ④")?;
    let now = r.time;
    glass
        .set_clear_glass(r.window.tree_mut(), true, now)
        .map_err(|e| format!("step 10 clear on: {e}"))?;
    glass
        .set_focus_mode(r.window.tree_mut(), true, now)
        .map_err(|e| format!("step 10 focus on: {e}"))?;
    for _ in 0..4 {
        r.time += Duration::from_millis(500);
        let _ = r.paint().map_err(|e| format!("step 10 settle: {e}"))?;
    }
    r.frame()?;
    let _ = r.paint().map_err(|e| format!("step 10 final paint: {e}"))?;
    if (glass.sidebar_blur_sigma() - 16.0).abs() > 0.3 {
        return Err(format!(
            "Expected Clear glass settled sigma ~16pt, got {}",
            glass.sidebar_blur_sigma()
        )
        .into());
    }
    let demand = r.window.tree().frame_demand();
    let sched = r.scheduler.schedule();
    if demand.needs_frame() || sched.request_frame {
        return Err(format!(
            "Expected zero frame demand after View ④ ClearGlassStudio settled (demand={demand:?}, sched={sched:?})"
        )
        .into());
    }
    Ok(())
}

/// Renders six representative `1440 x 920` offscreen `vello_cpu` PNG frames into `directory`.
///
/// # Errors
/// Returns rendering, encoding, or filesystem errors.
pub fn render(directory: &Path) -> Result<()> {
    fs::create_dir_all(directory)?;
    let mut r = Replay::new(!cfg!(target_os = "macos"))?;
    r.window.host().state.live_stream.set(false)?;
    r.advance_frames(40)?;

    // 01: Main Stage (ObsidianDark)
    r.window.host().state.active_view.set(0)?;
    r.window
        .host()
        .state
        .appearance
        .set(LuminousAppearance::ObsidianDark)?;
    let s1 = r.paint()?;
    write_png(&directory.join("01-main-stage-dark.png"), &s1)?;

    // 02: Main Stage (PorcelainLight)
    r.window
        .host()
        .state
        .appearance
        .set(LuminousAppearance::PorcelainLight)?;
    let s2 = r.paint()?;
    write_png(&directory.join("02-main-stage-light.png"), &s2)?;

    // 03: Command Palette with Comet Active Pill (ObsidianDark)
    r.window
        .host()
        .state
        .appearance
        .set(LuminousAppearance::ObsidianDark)?;
    r.window.host().state.palette_open.set(true)?;
    r.advance_frames(4)?;
    let s3 = r.paint()?;
    write_png(&directory.join("03-command-palette-comet.png"), &s3)?;
    r.window.host().state.palette_open.set(false)?;
    r.frame()?;

    // 04: 8-Case Primitives Matrix (scrolled into view)
    if let Some(viewport) = r.find_scroll_viewport("Main stage scroll")? {
        r.window
            .tree_mut()
            .set_scroll_offset(viewport, Point::new(0.0, 760.0))?;
    }
    let s4 = r.paint()?;
    write_png(&directory.join("04-primitives-matrix.png"), &s4)?;

    // 05: View ② Screen 2 (100k Telemetry & Graph Workbench)
    r.window.host().state.active_view.set(1)?;
    r.window.host().state.gallery_screen.set(1)?;
    r.advance_frames(3)?;
    let s5 = r.paint()?;
    write_png(&directory.join("05-telemetry-workbench.png"), &s5)?;

    // 06: View ③ Before / After Split Comparison
    r.window.host().state.active_view.set(2)?;
    r.window.host().state.split_ratio.set(50.0)?;
    r.advance_frames(3)?;
    let s6 = r.paint()?;
    write_png(&directory.join("06-before-after-split.png"), &s6)?;

    // 07: View ④ Clear Glass Studio — Frosted Matte Acrylic (Clear glass = OFF)
    r.window.host().state.active_view.set(3)?;
    r.advance_frames(4)?;
    let glass = r
        .window
        .host()
        .state
        .handles
        .clear_glass
        .borrow()
        .clone()
        .ok_or("ClearGlassStudioHandle was not mounted for render")?;
    let now = r.time;
    glass.set_clear_glass(r.window.tree_mut(), false, now)?;
    glass.set_hovered_nav(r.window.tree_mut(), None)?;
    r.advance_frames(4)?;
    let s7 = r.paint()?;
    write_png(&directory.join("07-clear-glass-frosted-off.png"), &s7)?;

    // 08: View ④ Clear Glass Studio — Clear Liquid Glass (Clear glass = ON + Overview hovered)
    let now = r.time;
    glass.set_clear_glass(r.window.tree_mut(), true, now)?;
    glass.set_hovered_nav(r.window.tree_mut(), Some(0))?;
    for _ in 0..4 {
        r.time += Duration::from_millis(500);
        r.frame()?;
    }
    let s8 = r.paint()?;
    write_png(&directory.join("08-clear-glass-liquid-on.png"), &s8)?;

    Ok(())
}

fn write_png(path: &Path, scene: &PaintedScene) -> Result<()> {
    let image = oxiview::headless::render_headless_scene(
        scene,
        PixelSize {
            width: RENDER_WIDTH,
            height: RENDER_HEIGHT,
        },
    )?;
    let mut encoder = png::Encoder::new(
        BufWriter::new(File::create(path)?),
        image.width(),
        image.height(),
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(image.pixels())?;
    writer.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headless_exercise_passes() -> Result<()> {
        exercise()
    }
}
