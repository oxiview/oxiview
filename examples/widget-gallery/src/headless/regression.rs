use super::*;
use oxiview::Rect;
use oxiview::desktop::{PhysicalSize, ResizeToken, TextInputSnapshot, WindowId};
use oxiview::window::{FrameDemand, Schedule};

#[test]
fn exported_appearances_show_the_thumb_under_the_selected_option() -> Result {
    let mut replay = Replay::new()?;
    for appearance in [0, 1] {
        replay.set_appearance(appearance)?;
        let image = replay.raster(view::WIDTH, view::HEIGHT, 1.)?;
        let tree = replay.window.tree();
        let palette = tree.linear_palette();
        for index in [0, 1] {
            let face = replay
                .window
                .host()
                .controls
                .appearance
                .node(index)
                .ok_or("Missing option")?;
            let [left, top, right, _] = tree.bounds(face)?.edges();
            // Sample clear interior above the label, away from the thumb border and shadow.
            let x = ((left + right) / 2.) as usize;
            let y = (top + 4.) as usize;
            let offset = (y * image.width() as usize + x) * 4;
            let fill = if index != appearance {
                palette.container
            } else if appearance == 0 {
                palette.elevated
            } else {
                palette.container_high
            };
            let rgba = fill.to_srgb().map(|channel| (channel * 255.).round() as u8);
            assert_eq!(&image.pixels()[offset..offset + 4], &rgba);
        }
    }
    Ok(())
}

impl Replay {
    fn resize(&mut self, width: u32, height: u32, scale: u32) -> Result {
        self.send(|timestamp| WindowEvent::Resized {
            display_sync: false,
            physical_size: PhysicalSize {
                width: width * scale,
                height: height * scale,
            },
            scale_factor: f64::from(scale),
            predicted_presentation_timestamp: timestamp,
            refresh_interval: TICK,
            token: ResizeToken::new(WindowId::new(1), timestamp.as_millis() as u64),
        })?;
        let viewport = self.window.viewport();
        self.window.tree_mut().layout(viewport)?;
        Ok(())
    }

    fn wheel(&mut self, position: Point, delta_y: f64) -> Result {
        self.send(|timestamp| WindowEvent::Wheel {
            position,
            delta_x: 0.,
            delta_y,
            timestamp,
        })
    }

    fn settle_frame(&mut self) -> Result {
        assert!(self.scheduler.schedule().request_frame);
        assert!(self.scheduler.frame());
        // The first prediction starts any pending interaction transitions.
        self.window
            .tree_mut()
            .advance_style_transitions(self.time)?;
        self.time += Duration::from_secs(1);
        self.window
            .tree_mut()
            .advance_style_transitions(self.time)?;
        let frame = timing(self.time);
        let size = self.window.physical_size();
        self.paint_at(self.time, size, 1.)?;
        self.scheduler.produced(frame, self.time);
        self.scheduler
            .set_ui_frame_demand(self.window.tree().frame_demand());
        assert_eq!(self.scheduler.schedule(), Schedule::default());
        Ok(())
    }

    fn input(&mut self) -> Result<TextInputSnapshot> {
        let viewport = self.window.viewport();
        self.window
            .tree_mut()
            .focused_text_input_snapshot(viewport)?
            .ok_or_else(|| "Missing focused text input snapshot".into())
    }

    fn edit(&mut self, edit: TextInputEdit) -> Result {
        let input = self.input()?;
        self.send(|timestamp| {
            WindowEvent::TextInput(TextInputEvent {
                session: input.session,
                revision: input.revision,
                sequence: input.acknowledged + 1,
                timestamp,
                edit,
            })
        })
    }

    pub(crate) fn assert_visible(&self, node: NodeId) -> Result {
        let tree = &self.window.tree();
        let bounds = tree.bounds(node)?;
        assert_inside(bounds, tree.bounds(self.window.host().nodes.page)?);
        let mut hit = tree.hit_test(self.center(node)?)?;
        while let Some(target) = hit {
            if target == node {
                return Ok(());
            }
            hit = tree.parent(target)?;
        }
        Err(format!("Control {node:?} is not hittable at {bounds:?}").into())
    }
}

fn assert_inside(inner: Rect, outer: Rect) {
    let [left, top, right, bottom] = inner.edges();
    let [x0, y0, x1, y1] = outer.edges();
    let tolerance = 0.01;
    assert!(
        right > left
            && bottom > top
            && left >= x0 - tolerance
            && top >= y0 - tolerance
            && right <= x1 + tolerance
            && bottom <= y1 + tolerance,
        "{inner:?} is outside {outer:?}"
    );
}

#[test]
fn captured_scrollbar_moves_at_limit_leave_scheduler_idle() -> Result {
    let mut replay = Replay::new()?;
    let viewport = replay.window.viewport();
    replay.window.tree_mut().layout(viewport)?;
    let list = replay.window.host().nodes.viewport;
    let scrollbar = &replay.window.host().controls.scrollbar;
    let track = scrollbar.node().ok_or("Missing scrollbar")?;
    let thumb = replay.center(scrollbar.thumb_node().ok_or("Missing thumb")?)?;
    let bottom = replay.window.tree().bounds(track)?.edges()[3];
    replay.send(|timestamp| WindowEvent::PointerButton {
        position: thumb,
        button: PointerButton::Primary,
        pressed: true,
        timestamp,
    })?;
    assert_eq!(replay.window.tree().capture_holder(), Some(track));
    replay.settle_frame()?;

    let before = replay.window.tree().scroll_offset(list)?;
    let end = Point::new(thumb.x(), bottom + 20.);
    replay.send(|timestamp| WindowEvent::PointerMoved {
        position: end,
        timestamp,
    })?;
    let offset = replay.window.tree().scroll_offset(list)?;
    assert!(offset.y() > before.y());
    assert_eq!(offset, replay.window.tree().scroll_max_offset(list)?);
    assert!(replay.window.tree().frame_demand().needs_paint);
    replay.settle_frame()?;

    for step in 1..=3 {
        let before = replay.window.tree().diagnostics();
        replay.send(|timestamp| WindowEvent::PointerMoved {
            position: Point::new(end.x(), end.y() + f64::from(step)),
            timestamp,
        })?;
        let tree = &replay.window.tree();
        let after = tree.diagnostics();
        assert_eq!(tree.capture_holder(), Some(track));
        assert!(after.dispatched_handlers > before.dispatched_handlers);
        assert_eq!(tree.scroll_offset(list)?, offset);
        assert_eq!(after.layout_passes, before.layout_passes);
        assert_eq!(tree.frame_demand(), FrameDemand::default());
        assert_eq!(
            replay.scheduler.schedule(),
            Schedule::default(),
            "Captured move {step} at the scroll limit requested work"
        );
    }
    Ok(())
}

#[test]
fn gallery_reflows_and_routes_nested_scrolling() -> Result {
    let mut replay = Replay::new()?;
    let page = replay.window.host().nodes.page;
    let list = replay.window.host().nodes.viewport;
    let row = check_composition_at_breakpoint(&mut replay, page, list)?;
    check_reflowed_actions(&mut replay)?;
    check_nested_scrolling(&mut replay, page, list, row)?;
    check_reflowed_appearance(&mut replay, page)
}

fn check_composition_at_breakpoint(
    replay: &mut Replay,
    page: NodeId,
    list: NodeId,
) -> Result<NodeId> {
    let controls = &replay.window.host().controls;
    let field = controls.name.node().ok_or("Missing field")?;
    // A short, wide window retains the two columns and exposes the form through page scrolling.
    replay.resize(view::WIDTH, 220, 1)?;
    assert!(replay.window.tree().scroll_max_offset(page)?.y() > 0.);
    assert!(
        replay.window.tree().bounds(field)?.edges()[2]
            < replay.window.tree().bounds(list)?.edges()[0]
    );
    replay.resize(view::WIDTH, view::HEIGHT, 1)?;
    assert_eq!(
        replay.window.tree().scroll_max_offset(page)?,
        Point::default()
    );
    replay.wheel(replay.center(list)?, 160.)?;
    let row = replay
        .window
        .host()
        .records
        .row_node(6)
        .ok_or("Missing scrolled row")?;
    replay.click(field)?;
    let original = replay.input()?;
    replay.edit(TextInputEdit::SetMarked {
        range: 0..original.text.len(),
        text: "Design".into(),
        selection: 6..6,
    })?;
    let marked = replay.input()?;
    assert_eq!(marked.marked, Some(0..6));

    // Resize across the breakpoint using logical points on a high-density screen.
    replay.resize(320, 220, 2)?;
    assert_eq!(replay.window.tree().focused_node(), Some(field));
    assert_eq!(replay.window.host().controls.name.node(), Some(field));
    assert_eq!(replay.window.host().nodes.viewport, list);
    assert_eq!(replay.window.host().records.row_node(6), Some(row));
    assert_eq!(replay.window.tree().scroll_offset(list)?.y(), 160.);
    let narrowed = replay.input()?;
    assert_eq!(narrowed.session, marked.session);
    assert_eq!(narrowed.marked, marked.marked);
    assert_eq!(narrowed.text, marked.text);
    assert_inside(narrowed.caret, replay.window.tree().bounds(field)?);
    replay.assert_visible(field)?;
    replay.edit(TextInputEdit::Commit {
        range: narrowed.marked.ok_or("Missing active mark")?,
        text: "Design".into(),
        kind: TextCommitKind::Composition,
    })?;
    assert_eq!(replay.value(field)?, "Design");

    Ok(row)
}

fn check_reflowed_actions(replay: &mut Replay) -> Result {
    let controls = &replay.window.host().controls;
    let numbers = controls.numbers.node().ok_or("Missing checkbox")?;
    let apply = controls.apply.node().ok_or("Missing Apply button")?;
    let reset = controls.reset.node().ok_or("Missing Reset button")?;
    let finish = controls.finish.node().ok_or("Missing Finish button")?;
    replay.key(KeyCode::Tab)?;
    assert_eq!(replay.window.tree().focused_node(), Some(numbers));
    replay.assert_visible(numbers)?;
    replay.key(KeyCode::Tab)?;
    assert_eq!(replay.window.tree().focused_node(), Some(apply));
    replay.assert_visible(apply)?;
    replay.click(apply)?;
    assert_eq!(
        replay.window.host().pending_name().as_deref(),
        Some("Design")
    );
    replay.wheel(Point::new(8., 100.), 48.)?;
    replay.assert_visible(reset)?;
    replay.assert_visible(finish)?;
    assert!(
        replay.window.tree().bounds(finish)?.edges()[1]
            > replay.window.tree().bounds(apply)?.edges()[1]
    );
    replay.click(finish)?;
    assert!(replay.window.host().pending_name().is_none());

    Ok(())
}

fn check_nested_scrolling(replay: &mut Replay, page: NodeId, list: NodeId, row: NodeId) -> Result {
    let controls = &replay.window.host().controls;
    let scrollbar = controls.scrollbar.node().ok_or("Missing scrollbar")?;
    let outer_before = replay.window.tree().scroll_offset(page)?.y();
    replay.wheel(Point::new(8., 100.), 1_000.)?;
    let outer_end = replay.window.tree().scroll_offset(page)?.y();
    assert!(outer_end > outer_before);
    assert_eq!(outer_end, replay.window.tree().scroll_max_offset(page)?.y());
    assert_eq!(replay.window.tree().scroll_offset(list)?.y(), 160.);
    let list_bounds = replay.window.tree().bounds(list)?;
    let bar_bounds = replay.window.tree().bounds(scrollbar)?;
    let page_bounds = replay.window.tree().bounds(page)?;
    assert_inside(list_bounds, page_bounds);
    assert_inside(bar_bounds, page_bounds);
    assert!(list_bounds.edges()[2] < bar_bounds.edges()[0]);
    assert_inside(replay.window.tree().bounds(row)?, list_bounds);
    assert!(replay.window.host().records.mounted_rows().count() < view::COUNT);

    let position = replay.center(list)?;
    replay.wheel(position, 32.)?;
    assert_eq!(replay.window.tree().scroll_offset(list)?.y(), 192.);
    assert_eq!(replay.window.tree().scroll_offset(page)?.y(), outer_end);
    replay.click(scrollbar)?;
    replay.key(KeyCode::End)?;
    let last = replay
        .window
        .host()
        .records
        .row_node(view::COUNT as u64)
        .ok_or("Missing last row")?;
    let viewport = replay.window.viewport();
    replay.window.tree_mut().layout(viewport)?;
    assert_inside(replay.window.tree().bounds(last)?, list_bounds);
    assert_eq!(replay.value(scrollbar)?, "100%");

    // Once the list reaches its top, the remaining wheel delta moves the page.
    let list_end = replay.window.tree().scroll_offset(list)?.y();
    replay.wheel(position, -list_end - 24.)?;
    assert_eq!(replay.window.tree().scroll_offset(list)?, Point::default());
    assert_eq!(
        replay.window.tree().scroll_offset(page)?.y(),
        outer_end - 24.
    );
    replay.wheel(Point::new(8., 100.), -outer_end)?;
    assert_eq!(replay.window.tree().scroll_offset(page)?, Point::default());
    Ok(())
}

fn check_reflowed_appearance(replay: &mut Replay, page: NodeId) -> Result {
    let controls = &replay.window.host().controls;
    let light = controls.appearance.node(0).ok_or("Missing Light segment")?;
    let dark = controls.appearance.node(1).ok_or("Missing Dark segment")?;
    let scrollbar = controls.scrollbar.node().ok_or("Missing scrollbar")?;
    replay.assert_visible(light)?;
    replay.assert_visible(dark)?;
    replay.click(dark)?;
    assert_eq!(replay.window.tree().appearance_mode(), AppearanceMode::Dark);

    replay.resize(view::WIDTH, view::HEIGHT, 1)?;
    assert_eq!(replay.window.tree().focused_node(), Some(dark));
    assert_eq!(
        replay.window.host().controls.scrollbar.node(),
        Some(scrollbar)
    );
    assert_eq!(replay.window.tree().scroll_offset(page)?, Point::default());
    assert_eq!(
        replay.window.tree().scroll_max_offset(page)?,
        Point::default()
    );
    Ok(())
}

fn editor_pixels(replay: &mut Replay, field: NodeId) -> Result<Vec<u8>> {
    let size = replay.window.physical_size();
    let frame = replay.paint_at(replay.time, size, 1.)?;
    let pixels = render_headless_scene(
        &frame,
        PixelSize {
            width: view::WIDTH,
            height: view::HEIGHT,
        },
    )?;
    let [left, top, right, bottom] = replay
        .window
        .tree()
        .bounds(field)?
        .edges()
        .map(|edge| edge as usize);
    let stride = pixels.width() as usize * 4;
    let interior = (top + 4..bottom - 4).flat_map(|y| {
        let start = y * stride + (left + 4) * 4;
        let end = y * stride + (right - 4) * 4;
        pixels.pixels()[start..end].iter().copied()
    });
    Ok(interior.collect())
}

#[test]
fn reset_repaints_a_previously_valid_name() -> Result {
    let mut replay = Replay::new()?;
    let field = replay
        .window
        .host()
        .controls
        .name
        .node()
        .ok_or("Missing field")?;
    let reset = replay
        .window
        .host()
        .controls
        .reset
        .node()
        .ok_or("Missing Reset button")?;
    replay.click(reset)?;
    assert!(!replay.window.host().is_invalid());
    let clean = editor_pixels(&mut replay, field)?;

    replay.click(field)?;
    let input = replay.input()?;
    let previous = "Design Studio";
    replay.edit(TextInputEdit::Commit {
        range: 0..input.text.len(),
        text: previous.into(),
        kind: TextCommitKind::Typing,
    })?;
    assert!(!replay.window.host().is_invalid());
    assert_eq!(replay.value(field)?, previous);
    replay.window.tree_mut().focus(reset)?;
    assert!(editor_pixels(&mut replay, field)? != clean);

    replay.click(reset)?;
    assert_eq!(replay.value(field)?, crate::DEFAULT_NAME);
    assert_eq!(
        replay
            .window
            .host()
            .controls
            .name
            .editor()
            .borrow()
            .source(),
        crate::DEFAULT_NAME
    );
    assert!(
        editor_pixels(&mut replay, field)? == clean,
        "Reset left stale editor pixels"
    );
    Ok(())
}
