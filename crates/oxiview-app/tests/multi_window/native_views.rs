use super::*;
use oxiview_base::{NativeViewHandle, Rect};
use oxiview_core::{FocusEventKind, FocusPolicy, node};
use oxiview_platform::{KeyCode, KeyModifiers};
use oxiview_platform_headless::KeyTransition;
use oxiview_style::{Length, Style};

#[test]
fn driver_and_tab_transfer_native_focus_in_both_directions()
-> Result<(), Box<dyn std::error::Error>> {
    let view = NativeViewHandle::placeholder();
    let native_id = view.id();
    let (tx, rx) = mpsc::channel();
    let run = Run::start(vec![AppWindow::view(config(60.), move |_, _| {
        let control = |label, native| {
            let tx = tx.clone();
            let mut style = Style::default();
            style.layout.width = Length::Points(10.);
            style.layout.height = Length::Points(6.);
            let builder = node().style(style);
            let builder = if native {
                builder.native_view(view.clone())
            } else {
                builder.focusable(FocusPolicy::Tab)
            };
            builder.on_focus(move |event, tree, _| {
                if event.kind == FocusEventKind::Focus {
                    let _ = tx.send((label, tree.focused_node() == Some(event.target)));
                }
            })
        };
        node().children([
            control("before", false),
            control("video", true),
            control("after", false),
        ])
    })]);
    let (window, output) = &run.windows[0];
    let id = *window;
    output
        .wait_frame_timeout(0, WAIT)?
        .ok_or("missing initial presentation")?;
    let state = || run.driver.native_child_views(id);
    let initial = state()?.pop().ok_or("missing player")?;
    assert_eq!(initial.frame.size(), Size::new(10., 6.));
    assert_eq!(initial.frame, initial.clip);
    assert!(initial.visible && !initial.focused);
    let tab = |shift| {
        for pressed in [true, false] {
            run.driver.key_transition(
                id,
                KeyTransition {
                    code: KeyCode::Tab,
                    logical: KeyCode::Tab.us_logical_key(),
                    modifiers: KeyModifiers {
                        shift,
                        ..Default::default()
                    },
                    pressed,
                    repeat: false,
                    timestamp: None,
                },
            )?;
        }
        Ok::<_, oxiview_platform_headless::DriverError>(())
    };
    let wait_focus = |expected| wait_child(&run.driver, id, output, |v| v.focused == expected);
    for (shift, target) in [
        (false, "before"),
        (false, "video"),
        (false, "after"),
        (true, "video"),
        (true, "before"),
    ] {
        tab(shift)?;
        assert_eq!(rx.recv_timeout(WAIT)?, (target, true));
        wait_focus(target == "video")?;
    }
    run.driver.native_view_focus(id, native_id, true)?;
    assert_eq!(rx.recv_timeout(WAIT)?, ("video", true));
    wait_focus(true)?;
    run.driver.native_view_focus(id, native_id, false)?;
    wait_focus(false)?;
    assert_ne!(state()?[0].clip, Rect::default());
    let driver = run.driver.clone();
    run.close(id);
    run.finish()?;
    assert!(driver.native_child_views(id)?.is_empty());
    Ok(())
}

fn wait_child(
    driver: &Driver,
    id: WindowId,
    output: &HeadlessOutput,
    expected: impl Fn(&oxiview_platform_headless::NativeChildViewState) -> bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let deadline = Instant::now() + WAIT;
    while !driver
        .native_child_views(id)?
        .first()
        .is_some_and(&expected)
    {
        let count = output.snapshot()?.presents;
        driver.advance_by(INTERVAL)?;
        let _ = output.wait_frame_timeout(count, Duration::from_millis(5))?;
        if Instant::now() >= deadline {
            return Err("native view frame missing".into());
        }
    }
    Ok(())
}

#[test]
fn headless_wheel_updates_clip_and_hides_a_scrolled_out_child()
-> Result<(), Box<dyn std::error::Error>> {
    fn fixed(width: f64, height: f64) -> Style {
        let mut style = Style::default();
        style.layout.width = Length::Points(width);
        style.layout.height = Length::Points(height);
        style.layout.flex_shrink = 0.;
        style
    }
    let attributes = WindowAttributes {
        logical_size: Size::new(360., 200.),
        ..config(360.)
    };
    let run = Run::start(vec![AppWindow::view(attributes, |_, _| {
        node()
            .style(fixed(200., 100.))
            .on_setup(|tree, id| {
                tree.set_scroll_content_extent(id, Size::new(320., 900.))
                    .map(|_| ())
            })
            .child(
                node()
                    .style(fixed(320., 180.))
                    .native_view(NativeViewHandle::placeholder()),
            )
    })]);
    let (id, output) = &run.windows[0];
    wait_child(&run.driver, *id, output, |v| {
        v.visible && v.clip == Rect::new(0., 0., 200., 100.)
    })?;
    let scroll = |delta_y| {
        run.driver
            .wheel(*id, Point::new(25., 25.), 0., delta_y, None)
    };
    scroll(90.)?;
    wait_child(&run.driver, *id, output, |v| {
        v.visible
            && v.frame == Rect::new(0., -90., 320., 90.)
            && v.clip == Rect::new(0., 0., 200., 90.)
    })?;
    scroll(200.)?;
    wait_child(&run.driver, *id, output, |v| {
        !v.visible && v.clip.size().height() == 0.
    })?;
    run.close(*id);
    run.finish()?;
    Ok(())
}
