use crate::{Gallery, Intent, Result, view};
use oxiview_base::Point;
use oxiview_core::NodeId;
use oxiview_platform::{
    KeyCode, KeyModifiers, PointerButton, TextCommitKind, TextInputEdit, TextInputEvent,
    WindowEvent,
};
use oxiview_render_cpu::{CpuRenderer, PixelSize, Renderer};
use oxiview_style::AppearanceMode;
use oxiview_window::{Application, FrameKind, FrameTiming, Scheduler};
use std::{
    fs::{self, File},
    io::BufWriter,
    path::Path,
    time::Duration,
};

#[cfg(test)]
mod checkbox;
#[cfg(test)]
mod pointer_cursor;
#[cfg(test)]
mod regression;

const TICK: Duration = Duration::from_millis(16);

pub(crate) fn render(directory: &Path) -> Result {
    fs::create_dir_all(directory)?;
    let mut gallery = Gallery::new(true)?;
    for (index, name) in ["light.png", "dark.png"].into_iter().enumerate() {
        gallery.perform(Intent::Appearance(index))?;
        let frame = gallery.paint(timing(Duration::ZERO), gallery.physical_size, 1.)?;
        let pixels = CpuRenderer.render(
            &frame.scene,
            frame.root,
            PixelSize {
                width: view::WIDTH,
                height: view::HEIGHT,
            },
        )?;
        let path = directory.join(name);
        let output = BufWriter::new(File::create(&path)?);
        let mut png = png::Encoder::new(output, pixels.width(), pixels.height());
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        let mut writer = png.write_header()?;
        writer.write_image_data(pixels.pixels())?;
        writer.finish()?;
        println!("{}", path.canonicalize()?.display());
    }
    Ok(())
}

pub(crate) fn exercise() -> Result {
    let mut replay = Replay {
        gallery: Gallery::new(true)?,
        scheduler: Scheduler::default(),
        time: Duration::ZERO,
    };
    let field = replay
        .gallery
        .controls
        .name
        .node()
        .ok_or("Missing text field")?;
    let apply = replay
        .gallery
        .controls
        .apply
        .node()
        .ok_or("Missing primary button")?;
    let finish = replay
        .gallery
        .controls
        .finish
        .node()
        .ok_or("Missing finish button")?;
    let reset = replay
        .gallery
        .controls
        .reset
        .node()
        .ok_or("Missing reset button")?;
    let numbers = replay
        .gallery
        .controls
        .numbers
        .node()
        .ok_or("Missing row-number toggle")?;
    let scrollbar = replay
        .gallery
        .controls
        .scrollbar
        .node()
        .ok_or("Missing scrollbar")?;

    let tree = &mut replay.gallery.tree;
    tree.layout(view::SIZE)?;
    let row = replay
        .gallery
        .records
        .row_node(1)
        .ok_or("Missing first virtual row")?;
    let viewport = tree.bounds(replay.gallery.nodes.viewport)?;
    let row_bounds = tree.bounds(row)?;
    let [left, top, right, bottom] = viewport.edges();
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

    replay.key(KeyCode::Tab)?;
    replay.key(KeyCode::ArrowRight)?;
    require(
        replay.gallery.tree.appearance_mode() == AppearanceMode::Dark,
        "Arrow did not select Dark",
    )?;
    let dark = replay.gallery.controls.appearance.node(1);
    require(
        replay.gallery.tree.focused_node() == dark,
        "Focus did not follow the segment selection",
    )?;
    replay.key(KeyCode::ArrowLeft)?;
    require(
        replay.gallery.tree.appearance_mode() == AppearanceMode::Light,
        "Arrow did not select Light",
    )?;
    replay.key(KeyCode::Tab)?;
    require(
        replay.gallery.tree.focused_node() == Some(field),
        "Tab did not focus the workspace name",
    )?;

    replay.click(apply)?;
    require(
        replay.gallery.validation.is_some() && replay.gallery.pending_name.is_none(),
        "An invalid workspace name was accepted",
    )?;
    let snapshot = replay
        .gallery
        .tree
        .focused_text_input_snapshot(view::SIZE)?
        .ok_or("Missing editor session")?;
    let replacement = "Design Studio";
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
        replay.gallery.validation.is_none() && replay.value(field)? == replacement,
        "Committed input did not clear validation or update semantics",
    )?;

    replay.key(KeyCode::Tab)?;
    require(
        replay.gallery.tree.focused_node() == Some(numbers),
        "Tab did not focus the checkbox",
    )?;
    replay.key(KeyCode::Space)?;
    require(
        !replay.gallery.numbered && replay.value(numbers)? == "false",
        "Space did not toggle row numbers",
    )?;
    replay.key(KeyCode::Tab)?;
    require(
        replay.gallery.tree.focused_node() == Some(apply),
        "Tab did not focus Apply name",
    )?;
    let button_width = replay.gallery.tree.bounds(apply)?.size().width();
    replay.key(KeyCode::Enter)?;
    require(
        replay.value(apply)? == "loading" && replay.gallery.tree.interaction_state(apply)?.disabled,
        "Enter did not start the busy button and block activation",
    )?;
    require(
        (replay.gallery.tree.bounds(apply)?.size().width() - button_width).abs() < 0.01,
        "The busy button changed width",
    )?;
    replay.click(apply)?;
    require(
        replay.gallery.pending_name.as_deref() == Some(replacement),
        "Busy activation changed the pending name",
    )?;
    replay.click(finish)?;
    require(
        replay.value(apply)?.is_empty() && replay.gallery.pending_name.is_none(),
        "Finish did not clear the busy state",
    )?;
    replay.click(reset)?;
    require(
        replay.value(field)? == crate::DEFAULT_NAME,
        "Reset did not restore the default name",
    )?;

    replay.click(scrollbar)?;
    replay.key(KeyCode::End)?;
    require(
        replay.value(scrollbar)? == "100%"
            && replay
                .gallery
                .records
                .row_node(view::COUNT as u64)
                .is_some(),
        "End did not scroll to the final virtual row",
    )?;
    require(
        replay.gallery.records.row_node(1).is_none(),
        "The first row stayed mounted outside the viewport",
    )?;
    let position = replay.center(replay.gallery.nodes.viewport)?;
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

    println!(
        "Headless gallery passed: keyboard focus, both appearances, text validation, row-number toggle, busy/finish/reset, and virtual scrolling."
    );
    Ok(())
}

struct Replay {
    gallery: Gallery,
    scheduler: Scheduler,
    time: Duration,
}

impl Replay {
    fn send(&mut self, build: impl FnOnce(Duration) -> WindowEvent) -> Result {
        self.time += TICK;
        self.gallery
            .handle(&build(self.time), &mut self.scheduler)?;
        Ok(())
    }

    fn center(&self, id: NodeId) -> Result<Point> {
        let [left, top, right, bottom] = self.gallery.tree.bounds(id)?.edges();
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
            .gallery
            .tree
            .semantics(id)?
            .ok_or("Missing control semantics")?
            .value)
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

#[test]
fn gallery_behaves_headlessly() -> Result {
    exercise()
}
