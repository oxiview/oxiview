use super::{Result, TICK, view};
use crate::{AppResult, app_error, open};
use oxiview::desktop::{
    PhysicalSize, Platform, PointerCursor, WindowAttributes, WindowEndpoint, WindowId,
};
use oxiview::headless::{HeadlessControl, HeadlessPlatform};
use oxiview::input::Action;
use oxiview::window::{PaintedScene, PresentationOutcome, Presenter, WindowTask, WindowTurn};
use oxiview::{NodeId, Point, Rect};
use std::{sync::mpsc, time::Duration};

struct NoOutput;

impl Presenter for NoOutput {
    fn configure(&mut self, _: PhysicalSize, _: f64, _: bool) -> AppResult {
        Ok(())
    }

    fn present(&mut self, _: &PaintedScene) -> AppResult<PresentationOutcome> {
        Ok(PresentationOutcome::Presented)
    }
}

fn drain(mut task: WindowTask<'_>) -> Result<WindowTask<'_>> {
    loop {
        match task.poll()? {
            WindowTurn::Progress(next) => task = next,
            WindowTurn::Idle { window, .. } => return Ok(window),
            WindowTurn::Finished => return Err("Gallery window closed during cursor test".into()),
        }
    }
}

fn mounted(id: Option<NodeId>, name: &str) -> AppResult<NodeId> {
    id.ok_or_else(|| app_error(format!("{name} did not mount")))
}

fn center(rect: Rect) -> Point {
    let [left, top, right, bottom] = rect.edges();
    Point::new((left + right) / 2., (top + bottom) / 2.)
}

fn check_gallery(
    driver: HeadlessControl,
    id: WindowId,
    endpoint: Box<dyn WindowEndpoint>,
) -> Result {
    use PointerCursor::{Default, Hand, NotAllowed, Text};

    let mut fixture = None;
    let task = WindowTask::new(endpoint, |endpoint| {
        let mut window = open(true)?;
        let light = mounted(window.host().controls.appearance.node(0), "Light option")?;
        let dark = mounted(window.host().controls.appearance.node(1), "Dark option")?;
        let checkbox = mounted(
            window.host().controls.numbers.node(),
            "Row numbers checkbox",
        )?;
        let [mark, label] = window.tree().children(checkbox)? else {
            return Err(app_error("Expected the checkbox mark and label"));
        };
        let label = center(window.tree().bounds(*label)?);
        let mark = center(window.tree().bounds(*mark)?);
        let [left, top, right, bottom] = window.tree().bounds(checkbox)?.edges();
        let middle = (top + bottom) / 2.;
        let leading_padding = Point::new(left + 2., middle);
        let trailing_padding = Point::new(right - 2., middle);
        for position in [mark, label, leading_padding, trailing_padding] {
            assert_eq!(window.tree().hit_test(position)?, Some(checkbox));
        }

        let reset = mounted(window.host().controls.reset.node(), "Reset button")?;
        let finish = mounted(window.host().controls.finish.node(), "Finish button")?;
        let record = mounted(window.host().records.row_node(1), "First record")?;
        let editor = mounted(window.host().controls.name.node(), "Workspace name editor")?;
        let editor_host = mounted(window.tree().parent(editor)?, "Editor container")?;
        window.tree_mut().register_action(
            editor_host,
            Action::new("test.activate", "Activate"),
            |_, _, _| {},
        )?;
        window
            .tree_mut()
            .set_activation_action(editor_host, Some("test.activate".into()))?;
        assert_eq!(
            window
                .tree()
                .hit_test(center(window.tree().bounds(editor)?))?,
            Some(editor)
        );

        let targets = [
            ("Light option", center(window.tree().bounds(light)?), Hand),
            ("Dark option", center(window.tree().bounds(dark)?), Hand),
            ("Checkbox mark", mark, Hand),
            ("Checkbox label", label, Hand),
            ("Checkbox leading padding", leading_padding, Hand),
            ("Checkbox trailing padding", trailing_padding, Hand),
            (
                "Disabled Finish button",
                center(window.tree().bounds(finish)?),
                NotAllowed,
            ),
            (
                "Sample record",
                center(window.tree().bounds(record)?),
                Default,
            ),
            ("Reset button", center(window.tree().bounds(reset)?), Hand),
        ];
        fixture = Some((
            targets,
            center(window.tree().bounds(editor)?),
            editor_host,
            window.tree().command_sender(),
            endpoint.waker(),
        ));
        Ok((Box::new(window), Box::new(NoOutput)))
    })?;
    let (targets, editor, editor_host, commands, waker) =
        fixture.ok_or("Missing cursor fixture")?;
    let mut task = drain(task)?;
    for (name, point, expected) in targets {
        driver.pointer_moved(id, point, None)?;
        task = drain(task)?;
        assert_eq!(driver.pointer_cursor(id)?, expected, "{name}");
    }
    driver.pointer_left(id, None)?;
    task = drain(task)?;
    assert_eq!(driver.pointer_cursor(id)?, Default);

    driver.pointer_moved(id, editor, None)?;
    task = drain(task)?;
    assert_eq!(driver.pointer_cursor(id)?, Text);
    commands.set_disabled(editor_host, true)?;
    waker.wake()?;
    let _task = drain(task)?;
    assert_eq!(driver.pointer_cursor(id)?, NotAllowed);
    Ok(())
}

#[test]
fn mounted_gallery_controls_publish_hand_over_their_actionable_faces() -> Result {
    let (platform, driver) = HeadlessPlatform::new(TICK)?;
    let (tx, rx) = mpsc::channel();
    platform.run(|context| {
        let window = context.create_window(WindowAttributes {
            title: "Gallery cursor test".into(),
            logical_size: view::SIZE,
            resize_timeout: Duration::from_millis(100),
        })?;
        let id = window.main.id();
        // The event loop publishes the initial resize before it runs this callback.
        context.dispatcher()?.dispatch(move |_| {
            let _ = tx.send(check_gallery(driver, id, window.endpoint));
        })
    })?;
    rx.recv()?
}
