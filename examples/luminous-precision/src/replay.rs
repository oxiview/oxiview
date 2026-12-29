//! Deterministic headless replay (`--headless`) and offscreen PNG export (`--render <dir>`).

mod checks;
#[cfg(test)]
mod glass_performance;
#[cfg(test)]
mod scroll;
#[cfg(test)]
mod stale;
#[cfg(test)]
mod steady;

use crate::Result;
use crate::app::{Host, Mode, SIZE};
use oxiview::desktop::{
    KeyCode, KeyModifiers, PhysicalSize, TextCommitKind, TextInputEdit, TextInputEvent,
    WindowEvent, WindowWake, WindowWaker,
};
use oxiview::luminous::LuminousAppearance;
use oxiview::style::AppearanceMode;
use oxiview::window::{Application, FrameKind, FrameTiming, PaintedScene, Scheduler};
use oxiview::{Affine, FramePolicy, ManagedWindow, NodeId, PixelSize, Point, UiTree};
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
        let mode = if deterministic {
            Mode::SingleFont
        } else {
            Mode::Preview
        };
        let host = Host::mount(&mut tree, mode)?;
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
        let size = self.window.viewport();
        self.window.tree_mut().layout(size)?;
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
            return Err("Command search did not acquire an editor".into());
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

    fn region(&self, label: &str) -> Result<NodeId> {
        let tree = self.window.tree();
        let mut stack = vec![tree.root()];
        while let Some(id) = stack.pop() {
            if tree.semantics(id)?.is_some_and(|s| s.label == label) {
                return Ok(id);
            }
            stack.extend(tree.children(id)?.iter().rev());
        }
        Err(format!("Missing region: {label}").into())
    }

    fn scroll_stage(&mut self, y: f64) -> Result<()> {
        let area = self.region("Main stage scroll")?;
        let viewport = *self
            .window
            .tree()
            .children(area)?
            .first()
            .ok_or("Missing stage viewport")?;
        self.window
            .tree_mut()
            .set_scroll_offset(viewport, Point::new(0.0, y))?;
        Ok(())
    }

    fn hover_tilt_sample(&mut self) -> Result<()> {
        let sample = self.region("Hover tilt sample")?;
        let top = self.window.tree().layout_bounds(sample)?.origin().y();
        self.scroll_stage(top - 280.0)?;
        self.frame()?;
        let [left, y, _, _] = self.window.tree().bounds(sample)?.edges();
        self.send(WindowEvent::PointerMoved {
            position: Point::new(left + 12.0, y + 12.0),
            timestamp: self.time + STEP,
        })?;
        self.advance_frames(12)?;
        let tree = self.window.tree();
        let style = tree.style(sample)?;
        let tilted = style.transform != Affine::IDENTITY;
        if style.border_gradient.is_none() || tilted == tree.reduced_motion() {
            return Err("The isolated tilt sample did not respond to hover as expected".into());
        }
        let mut ancestor = tree.parent(sample)?;
        while let Some(id) = ancestor {
            if tree.style(id)?.transform != Affine::IDENTITY {
                return Err("Hover tilt moved a surrounding container".into());
            }
            ancestor = tree.parent(id)?;
        }
        Ok(())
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

    r.check_stage_layout()?;
    r.check_hue_drag()?;
    r.check_loupe()?;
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

    // 6. Category filter switches across the 9-case primitive matrix.
    for filter in [1usize, 2, 3, 0] {
        r.window.host().state.matrix_filter.set(filter)?;
        r.frame()
            .map_err(|e| format!("step 6 filter {filter}: {e}"))?;
    }

    r.require_idle()?;
    r.hover_tilt_sample()?;
    r.send(WindowEvent::PointerLeft {
        timestamp: r.time + STEP,
    })?;
    r.scroll_stage(0.0)?;
    r.frame()?;
    exercise_overlays_and_views(&mut r)
}

fn exercise_overlays_and_views(r: &mut Replay) -> Result<()> {
    // 7. FLIP morph dialog open & ESC dismiss.
    r.click(r.region("Inspect card")?)?;
    r.advance_frames(2)
        .map_err(|e| format!("step 7 flip open: {e}"))?;
    if !r.window.host().state.flip_open.get()? {
        return Err("FLIP morph dialog did not open".into());
    }
    r.advance_frames(55)?;
    r.click(r.region("Show interactive example")?)?;
    r.advance_frames(2)?;
    if r.region("Show interactive example").is_ok() {
        return Err("FLIP example did not expand".into());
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
    r.text_input("Stitch")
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
    r.advance_frames(2)?;
    r.check_compare()?;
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

/// Renders fourteen representative `1440 x 920` offscreen `vello_cpu` PNG frames into `directory`.
///
/// # Errors
/// Returns rendering, encoding, or filesystem errors.
pub fn render(directory: &Path) -> Result<()> {
    fs::create_dir_all(directory)?;
    let mut r = Replay::new(false)?;
    r.advance_frames(65)?;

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
    r.advance_frames(65)?;
    let s2 = r.paint()?;
    write_png(&directory.join("02-main-stage-light.png"), &s2)?;

    r.window.host().state.live_stream.set(false)?;
    // 03: Command Palette with Comet Active Pill (ObsidianDark)
    r.window
        .host()
        .state
        .appearance
        .set(LuminousAppearance::ObsidianDark)?;
    r.advance_frames(65)?;
    r.window.host().state.palette_open.set(true)?;
    r.advance_frames(4)?;
    let s3 = r.paint()?;
    write_png(&directory.join("03-command-palette-comet.png"), &s3)?;
    r.window.host().state.palette_open.set(false)?;
    r.frame()?;

    r.click(r.region("Inspect card")?)?;
    r.advance_frames(60)?;
    write_png(&directory.join("10-telemetry-inspector.png"), &r.paint()?)?;
    r.key(KeyCode::Escape, KeyModifiers::default())?;
    r.advance_frames(15)?;
    let graph = r.region("bento-dag")?;
    r.scroll_stage(r.window.tree().layout_bounds(graph)?.origin().y() - 105.)?;
    write_png(&directory.join("11-signal-flow.png"), &r.paint()?)?;
    // 04: 9-Case Primitives Matrix (scrolled into view)
    let matrix = r.region("Optical primitive matrix")?;
    r.scroll_stage(r.window.tree().layout_bounds(matrix)?.origin().y() - 105.0)?;
    let s4 = r.paint()?;
    write_png(&directory.join("04-primitives-matrix.png"), &s4)?;

    // Capture the isolated motion sample before leaving the main stage.
    r.hover_tilt_sample()?;
    write_png(&directory.join("09-hover-tilt.png"), &r.paint()?)?;
    r.send(WindowEvent::PointerLeft {
        timestamp: r.time + STEP,
    })?;

    // 05: View ② Screen 2 (100k Telemetry & Graph Workbench)
    r.window.host().state.active_view.set(1)?;
    r.window.host().state.gallery_screen.set(1)?;
    r.advance_frames(3)?;
    let s5 = r.paint()?;
    write_png(&directory.join("05-telemetry-workbench.png"), &s5)?;

    for (index, name) in [(0, "12-gallery-stage.png"), (2, "13-gallery-controls.png")] {
        r.window.host().state.gallery_render_mode.set(0)?;
        r.window.host().state.gallery_screen.set(index)?;
        r.advance_frames(3)?;
        write_png(&directory.join(name), &r.paint()?)?;
    }

    // 06: View ③ Before / After Split Comparison
    r.window.host().state.active_view.set(2)?;
    r.window.host().state.split_ratio.set(50.0)?;
    r.advance_frames(3)?;
    let s6 = r.paint()?;
    write_png(&directory.join("06-before-after-split.png"), &s6)?;

    r.window.host().state.compare_pair.set(1)?;
    r.advance_frames(3)?;
    write_png(&directory.join("14-compare-controls.png"), &r.paint()?)?;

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

    // 08: Match the frosted view so only the glass treatment changes.
    let now = r.time;
    glass.set_clear_glass(r.window.tree_mut(), true, now)?;
    glass.set_hovered_nav(r.window.tree_mut(), None)?;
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
    fn main_stage_resize_preserves_graph_gutters_and_scroll_on_theme_change() -> Result<()> {
        use oxiview::desktop::{ResizeToken, WindowId};
        let mut r = Replay::new(false)?;
        r.window.host().state.live_stream.set(false)?;
        for (sequence, (width, height)) in [(1024, 768), (1920, 1080), (1440, 920)]
            .into_iter()
            .enumerate()
        {
            r.send(WindowEvent::Resized {
                display_sync: false,
                physical_size: PhysicalSize { width, height },
                scale_factor: 1.,
                predicted_presentation_timestamp: r.time + STEP,
                refresh_interval: STEP,
                token: ResizeToken::new(WindowId::new(1), sequence as u64 + 1),
            })?;
            r.advance_frames(3)?;
            r.check_stage_layout()?;
        }
        let slider = r.region("OKLCH Accent Hue")?;
        r.window.tree_mut().focus(slider)?;
        r.scroll_stage(156.)?;
        r.frame()?;
        r.window.host().state.toggle_appearance();
        r.advance_frames(5)?;
        let area = r.region("Main stage scroll")?;
        let tree = r.window.tree();
        let viewport = tree.children(area)?[0];
        assert_eq!(tree.scroll_offset(viewport)?.y(), 156.);
        assert_eq!(tree.focused_node(), Some(r.region("OKLCH Accent Hue")?));
        r.require_idle()
    }

    #[test]
    fn single_font_stage_gallery_and_comparison_have_finite_geometry() -> Result<()> {
        let mut r = Replay::new(true)?;
        r.window.host().state.live_stream.set(false)?;
        r.advance_frames(65)?;
        r.paint()?;
        r.check_stage_layout()?;
        for (view, max) in [(1, 3), (2, 2), (3, 1)] {
            r.window.host().state.active_view.set(view)?;
            for index in 0..max {
                if view == 1 {
                    r.window.host().state.gallery_screen.set(index)?;
                }
                if view == 2 {
                    r.window.host().state.compare_pair.set(index)?;
                }
                r.advance_frames(4)
                    .map_err(|e| format!("view={view} index={index}: {e}"))?;
                r.paint()
                    .map_err(|e| format!("paint view={view} index={index}: {e}"))?;
            }
        }
        Ok(())
    }

    #[test]
    fn headless_exercise_passes() -> Result<()> {
        exercise()
    }
}
