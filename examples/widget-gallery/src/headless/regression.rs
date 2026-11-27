use super::*;
use oxiview_base::Rect;
use oxiview_platform::{PhysicalSize, ResizeToken, TextInputSnapshot, WindowId};
use oxiview_window::{FrameDemand, Schedule};

impl Replay {
    fn new() -> Result<Self> {
        Ok(Self {
            gallery: Gallery::new(true)?,
            scheduler: Scheduler::default(),
            time: Duration::ZERO,
        })
    }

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
        self.gallery.tree.layout(self.gallery.viewport)?;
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
        self.gallery.tree.advance_style_transitions(self.time)?;
        self.time += Duration::from_secs(1);
        self.gallery.tree.advance_style_transitions(self.time)?;
        let frame = timing(self.time);
        self.gallery.paint(frame, self.gallery.physical_size, 1.)?;
        self.scheduler.produced(frame, self.time);
        self.scheduler
            .set_ui_frame_demand(self.gallery.tree.frame_demand());
        assert_eq!(self.scheduler.schedule(), Schedule::default());
        Ok(())
    }

    fn input(&mut self) -> Result<TextInputSnapshot> {
        self.gallery
            .tree
            .focused_text_input_snapshot(self.gallery.viewport)?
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

    fn assert_visible(&self, node: NodeId) -> Result {
        let tree = &self.gallery.tree;
        let bounds = tree.bounds(node)?;
        assert_inside(bounds, tree.bounds(self.gallery.nodes.page)?);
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
    replay.gallery.tree.layout(replay.gallery.viewport)?;
    let list = replay.gallery.nodes.viewport;
    let scrollbar = &replay.gallery.controls.scrollbar;
    let track = scrollbar.node().ok_or("Missing scrollbar")?;
    let thumb = replay.center(scrollbar.thumb_node().ok_or("Missing thumb")?)?;
    let bottom = replay.gallery.tree.bounds(track)?.edges()[3];
    replay.send(|timestamp| WindowEvent::PointerButton {
        position: thumb,
        button: PointerButton::Primary,
        pressed: true,
        timestamp,
    })?;
    assert_eq!(replay.gallery.tree.capture_holder(), Some(track));
    replay.settle_frame()?;

    let before = replay.gallery.tree.scroll_offset(list)?;
    let end = Point::new(thumb.x(), bottom + 20.);
    replay.send(|timestamp| WindowEvent::PointerMoved {
        position: end,
        timestamp,
    })?;
    let offset = replay.gallery.tree.scroll_offset(list)?;
    assert!(offset.y() > before.y());
    assert_eq!(offset, replay.gallery.tree.scroll_max_offset(list)?);
    assert!(replay.gallery.tree.frame_demand().needs_paint);
    replay.settle_frame()?;

    for step in 1..=3 {
        let before = replay.gallery.tree.diagnostics();
        replay.send(|timestamp| WindowEvent::PointerMoved {
            position: Point::new(end.x(), end.y() + f64::from(step)),
            timestamp,
        })?;
        let tree = &replay.gallery.tree;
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
    let controls = &replay.gallery.controls;
    let light = controls.appearance.node(0).ok_or("Missing Light segment")?;
    let dark = controls.appearance.node(1).ok_or("Missing Dark segment")?;
    let field = controls.name.node().ok_or("Missing field")?;
    let numbers = controls.numbers.node().ok_or("Missing checkbox")?;
    let apply = controls.apply.node().ok_or("Missing Apply button")?;
    let reset = controls.reset.node().ok_or("Missing Reset button")?;
    let finish = controls.finish.node().ok_or("Missing Finish button")?;
    let scrollbar = controls.scrollbar.node().ok_or("Missing scrollbar")?;
    let page = replay.gallery.nodes.page;
    let list = replay.gallery.nodes.viewport;

    // A short, wide window retains the two columns and exposes the form through page scrolling.
    replay.resize(view::WIDTH, 220, 1)?;
    assert!(replay.gallery.tree.scroll_max_offset(page)?.y() > 0.);
    assert!(
        replay.gallery.tree.bounds(field)?.edges()[2]
            < replay.gallery.tree.bounds(list)?.edges()[0]
    );
    replay.resize(view::WIDTH, view::HEIGHT, 1)?;
    assert_eq!(
        replay.gallery.tree.scroll_max_offset(page)?,
        Point::default()
    );
    replay.wheel(replay.center(list)?, 160.)?;
    let row = replay
        .gallery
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
    assert_eq!(replay.gallery.tree.focused_node(), Some(field));
    assert_eq!(replay.gallery.controls.name.node(), Some(field));
    assert_eq!(replay.gallery.nodes.viewport, list);
    assert_eq!(replay.gallery.records.row_node(6), Some(row));
    assert_eq!(replay.gallery.tree.scroll_offset(list)?.y(), 160.);
    let narrowed = replay.input()?;
    assert_eq!(narrowed.session, marked.session);
    assert_eq!(narrowed.marked, marked.marked);
    assert_eq!(narrowed.text, marked.text);
    assert_inside(narrowed.caret, replay.gallery.tree.bounds(field)?);
    replay.assert_visible(field)?;
    replay.edit(TextInputEdit::Commit {
        range: narrowed.marked.ok_or("Missing active mark")?,
        text: "Design".into(),
        kind: TextCommitKind::Composition,
    })?;
    assert_eq!(replay.value(field)?, "Design");

    replay.key(KeyCode::Tab)?;
    assert_eq!(replay.gallery.tree.focused_node(), Some(numbers));
    replay.assert_visible(numbers)?;
    replay.key(KeyCode::Tab)?;
    assert_eq!(replay.gallery.tree.focused_node(), Some(apply));
    replay.assert_visible(apply)?;
    replay.click(apply)?;
    assert_eq!(replay.gallery.pending_name.as_deref(), Some("Design"));
    replay.wheel(Point::new(8., 100.), 48.)?;
    replay.assert_visible(reset)?;
    replay.assert_visible(finish)?;
    assert!(
        replay.gallery.tree.bounds(finish)?.edges()[1]
            > replay.gallery.tree.bounds(apply)?.edges()[1]
    );
    replay.click(finish)?;
    assert!(replay.gallery.pending_name.is_none());

    let outer_before = replay.gallery.tree.scroll_offset(page)?.y();
    replay.wheel(Point::new(8., 100.), 1_000.)?;
    let outer_end = replay.gallery.tree.scroll_offset(page)?.y();
    assert!(outer_end > outer_before);
    assert_eq!(outer_end, replay.gallery.tree.scroll_max_offset(page)?.y());
    assert_eq!(replay.gallery.tree.scroll_offset(list)?.y(), 160.);
    let list_bounds = replay.gallery.tree.bounds(list)?;
    let bar_bounds = replay.gallery.tree.bounds(scrollbar)?;
    let page_bounds = replay.gallery.tree.bounds(page)?;
    assert_inside(list_bounds, page_bounds);
    assert_inside(bar_bounds, page_bounds);
    assert!(list_bounds.edges()[2] < bar_bounds.edges()[0]);
    assert_inside(replay.gallery.tree.bounds(row)?, list_bounds);
    assert!(replay.gallery.records.mounted_rows().count() < view::COUNT);

    let position = replay.center(list)?;
    replay.wheel(position, 32.)?;
    assert_eq!(replay.gallery.tree.scroll_offset(list)?.y(), 192.);
    assert_eq!(replay.gallery.tree.scroll_offset(page)?.y(), outer_end);
    replay.click(scrollbar)?;
    replay.key(KeyCode::End)?;
    let last = replay
        .gallery
        .records
        .row_node(view::COUNT as u64)
        .ok_or("Missing last row")?;
    replay.gallery.tree.layout(replay.gallery.viewport)?;
    assert_inside(replay.gallery.tree.bounds(last)?, list_bounds);
    assert_eq!(replay.value(scrollbar)?, "100%");

    // Once the list reaches its top, the remaining wheel delta moves the page.
    let list_end = replay.gallery.tree.scroll_offset(list)?.y();
    replay.wheel(position, -list_end - 24.)?;
    assert_eq!(replay.gallery.tree.scroll_offset(list)?, Point::default());
    assert_eq!(
        replay.gallery.tree.scroll_offset(page)?.y(),
        outer_end - 24.
    );
    replay.wheel(Point::new(8., 100.), -outer_end)?;
    assert_eq!(replay.gallery.tree.scroll_offset(page)?, Point::default());
    replay.assert_visible(light)?;
    replay.assert_visible(dark)?;
    replay.click(dark)?;
    assert_eq!(replay.gallery.tree.appearance_mode(), AppearanceMode::Dark);

    replay.resize(view::WIDTH, view::HEIGHT, 1)?;
    assert_eq!(replay.gallery.tree.focused_node(), Some(dark));
    assert_eq!(replay.gallery.controls.scrollbar.node(), Some(scrollbar));
    assert_eq!(replay.gallery.tree.scroll_offset(page)?, Point::default());
    assert_eq!(
        replay.gallery.tree.scroll_max_offset(page)?,
        Point::default()
    );
    Ok(())
}

fn editor_pixels(replay: &mut Replay, field: NodeId) -> Result<Vec<u8>> {
    let frame = replay
        .gallery
        .paint(timing(replay.time), replay.gallery.physical_size, 1.)?;
    let pixels = CpuRenderer.render(
        &frame.scene,
        frame.root,
        PixelSize {
            width: view::WIDTH,
            height: view::HEIGHT,
        },
    )?;
    let [left, top, right, bottom] = replay
        .gallery
        .tree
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
    let field = replay.gallery.controls.name.node().ok_or("Missing field")?;
    let reset = replay
        .gallery
        .controls
        .reset
        .node()
        .ok_or("Missing Reset button")?;
    replay.click(reset)?;
    assert!(replay.gallery.validation.is_none());
    let clean = editor_pixels(&mut replay, field)?;

    replay.click(field)?;
    let input = replay.input()?;
    let previous = "Design Studio";
    replay.edit(TextInputEdit::Commit {
        range: 0..input.text.len(),
        text: previous.into(),
        kind: TextCommitKind::Typing,
    })?;
    assert!(replay.gallery.validation.is_none());
    assert_eq!(replay.value(field)?, previous);
    replay.gallery.tree.focus(reset)?;
    assert!(editor_pixels(&mut replay, field)? != clean);

    replay.click(reset)?;
    assert_eq!(replay.value(field)?, crate::DEFAULT_NAME);
    assert_eq!(
        replay.gallery.controls.name.editor().borrow().source(),
        crate::DEFAULT_NAME
    );
    assert!(
        editor_pixels(&mut replay, field)? == clean,
        "Reset left stale editor pixels"
    );
    Ok(())
}

struct HoverSample {
    pixel: [u8; 4],
    animating: bool,
}

fn hover_sample(
    replay: &mut Replay,
    pixel: Point,
    at: u64,
    pointer: Option<Point>,
) -> Result<HoverSample> {
    let timestamp = Duration::from_millis(at);
    let event = if let Some(position) = pointer {
        WindowEvent::PointerMoved {
            position,
            timestamp,
        }
    } else {
        WindowEvent::Frame {
            predicted_presentation_timestamp: timestamp,
            refresh_interval: TICK,
        }
    };
    replay.gallery.handle(&event, &mut replay.scheduler)?;
    let frame = replay
        .gallery
        .paint(timing(timestamp), replay.gallery.physical_size, 1.)?;
    // Keep the Gallery viewport and scene intact. Rasterize only through the sample pixel.
    let pixels = CpuRenderer.render(
        &frame.scene,
        frame.root,
        PixelSize {
            width: pixel.x() as u32 + 1,
            height: pixel.y() as u32 + 1,
        },
    )?;
    let pixel = pixels
        .pixels()
        .last_chunk::<4>()
        .copied()
        .ok_or("Missing hover pixel")?;
    let tree = &replay.gallery.tree;
    if let Some(pointer) = pointer {
        assert_eq!(tree.hover_target(), tree.hit_test(pointer)?);
    }
    Ok(HoverSample {
        pixel,
        animating: tree.frame_demand().style_animation,
    })
}

fn assert_color_between(pixel: [u8; 4], from: [u8; 4], to: [u8; 4]) {
    for (value, (start, end)) in pixel.into_iter().zip(from.into_iter().zip(to)) {
        assert!(
            (start.min(end)..=start.max(end)).contains(&value),
            "{pixel:02x?} outside {from:02x?} to {to:02x?}"
        );
    }
}

fn assert_color_ramp(samples: &[HoverSample], from: [u8; 4], to: [u8; 4]) {
    let mut previous = from;
    for sample in samples {
        assert_color_between(sample.pixel, previous, to);
        previous = sample.pixel;
    }
    assert_eq!(previous, to);
}

#[test]
fn hover_backgrounds_follow_one_continuous_ramp() -> Result {
    enum Control {
        InactiveSegment,
        Checkbox,
        ResetButton,
    }

    for (appearance, reduced) in [(0, false), (1, false), (0, true), (1, true)] {
        for control in [
            Control::InactiveSegment,
            Control::Checkbox,
            Control::ResetButton,
        ] {
            let mut replay = Replay::new()?;
            replay.gallery.perform(Intent::Appearance(appearance))?;
            replay.gallery.handle(
                &WindowEvent::PreferencesChanged {
                    preferences: oxiview_platform::SystemPreferences {
                        reduced_motion: Some(reduced),
                        ..Default::default()
                    },
                },
                &mut replay.scheduler,
            )?;
            let controls = &replay.gallery.controls;
            let (node, label_index) = match control {
                Control::InactiveSegment => (
                    controls
                        .appearance
                        .node(1 - appearance)
                        .ok_or("Missing inactive segment")?,
                    0,
                ),
                Control::Checkbox => (controls.numbers.node().ok_or("Missing checkbox")?, 1),
                Control::ResetButton => (controls.reset.node().ok_or("Missing Reset button")?, 0),
            };
            replay.assert_visible(node)?;
            let tree = &replay.gallery.tree;
            let [left, top, _, bottom] = tree.bounds(node)?.edges();
            let label = *tree
                .children(node)?
                .get(label_index)
                .ok_or("Missing control label")?;
            let inside_child = replay.center(label)?;
            let pixel = Point::new(left.floor() + 4., ((top + bottom) / 2.).floor());
            let face = Point::new(pixel.x() + 0.5, pixel.y() + 0.5);
            let outside = Point::new(1., 1.);
            assert_eq!(tree.hit_test(face)?, Some(node));
            assert_eq!(tree.hit_test(inside_child)?, Some(node));
            assert_ne!(tree.hit_test(outside)?, Some(node));

            let mut sample = |at, pointer| hover_sample(&mut replay, pixel, at, pointer);
            let rest = sample(0, None)?.pixel;
            let enter = [
                sample(16, Some(face))?,
                sample(24, None)?,
                sample(32, None)?,
                sample(40, None)?,
                sample(40, Some(inside_child))?,
                sample(56, None)?,
                sample(16 + 79, None)?,
                sample(16 + 80, None)?,
                sample(112, None)?,
            ];
            let hover = enter[8].pixel;
            assert_ne!(rest, hover);
            assert_eq!(enter[3].pixel, enter[4].pixel, "Moving within the face");
            assert_eq!(enter[7].pixel, hover);
            assert!(!enter[7].animating, "Enter should settle at 80 ms");

            let exit = [
                sample(128, Some(outside))?,
                sample(136, None)?,
                sample(168, None)?,
                sample(128 + 79, None)?,
                sample(128 + 80, None)?,
                sample(224, None)?,
            ];
            assert_eq!(exit[4].pixel, rest);
            assert!(!exit[4].animating, "Exit should settle at 80 ms");

            let rapid = [
                sample(240, Some(face))?,
                sample(256, None)?,
                sample(256, Some(outside))?,
                sample(264, None)?,
                sample(272, None)?,
                sample(272, Some(inside_child))?,
                sample(280, None)?,
                sample(272 + 80, None)?,
            ];
            assert_eq!(rapid[7].pixel, hover);
            assert!(!rapid[7].animating, "Re-entry should settle at 80 ms");

            if reduced {
                for (samples, expected) in [
                    (&enter[..], hover),
                    (&exit[..], rest),
                    (&rapid[..2], hover),
                    (&rapid[2..5], rest),
                    (&rapid[5..], hover),
                ] {
                    for sample in samples {
                        assert_eq!(sample.pixel, expected);
                        assert!(!sample.animating);
                    }
                }
            } else {
                assert!(enter[6].animating && exit[3].animating);
                assert_eq!(enter[0].pixel, rest, "Enter before the first frame");
                assert_eq!(exit[0].pixel, hover, "Exit before the first frame");
                for first_frame in [&enter[1], &exit[1]] {
                    assert_ne!(first_frame.pixel, rest);
                    assert_ne!(first_frame.pixel, hover);
                }
                assert_color_ramp(&enter, rest, hover);
                assert_color_ramp(&exit, hover, rest);
                assert_eq!(rapid[1].pixel, rapid[2].pixel, "Rapid exit continuity");
                assert_eq!(rapid[4].pixel, rapid[5].pixel, "Rapid re-entry continuity");
                for sample in rapid {
                    assert_color_between(sample.pixel, rest, hover);
                }
            }
        }
    }
    Ok(())
}
