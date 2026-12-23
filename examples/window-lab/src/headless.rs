//! Virtual-time replay clicks measured control centers in a live hosted pair.
//! Wall-clock bounds only detect missing worker or presentation notifications.

use crate::{Lab, Result, SECOND, attributes, view::Ui};
use oxiview::{
    AppWindow, NodeId, Point, UiTree,
    desktop::{
        ClipboardRequest, ClipboardResponse, EventLoopDispatcher, FilePanelKind, PointerButton,
        TextCommitKind, TextInputEdit, TextInputEvent, WindowId,
    },
    headless::{HeadlessControl, HeadlessPlatform, run_headless_multi_window},
};
use std::{sync::mpsc, thread, time::Duration};

const FRAME: Duration = Duration::from_millis(16);
const WAIT: Duration = Duration::from_secs(10);

pub(crate) enum Observation {
    Frame(WindowId, Result<Targets>),
    Tick(u64),
    Woke(usize),
}

pub(crate) struct Targets {
    title: Point,
    note: Point,
    secure: Point,
    copy: Point,
    open: Point,
    save: Point,
    wake: Point,
    new_window: Point,
}

pub(crate) fn targets(tree: &UiTree, ui: &Ui) -> Result<Targets> {
    let center = |node: Option<NodeId>| -> Result<Point> {
        let [left, top, right, bottom] = tree.bounds(node.ok_or("missing control")?)?.edges();
        if left >= right || top >= bottom {
            return Err("empty control bounds".into());
        }
        Ok(Point::new((left + right) / 2., (top + bottom) / 2.))
    };
    Ok(Targets {
        title: center(ui.title.node())?,
        note: center(ui.body.node())?,
        secure: center(ui.secure.node())?,
        copy: center(ui.copy.node())?,
        open: center(ui.open.node())?,
        save: center(ui.save.node())?,
        wake: center(ui.wake.node())?,
        new_window: center(ui.new_window.node())?,
    })
}

pub(crate) fn exercise() -> Result {
    let (platform, driver) = HeadlessPlatform::new(FRAME)?;
    let (tx, rx) = mpsc::channel();
    let first = AppWindow::try_hosted(attributes(), move |context, tree| {
        Lab::mount(context, tree, Some(tx))
    });
    let mut control = None;
    run_headless_multi_window(platform, vec![first], |context, windows| {
        let id = windows
            .first()
            .ok_or_else(|| {
                oxiview::desktop::Error::OperationFailed("missing initial window".into())
            })?
            .0;
        let exit = Exit(context.dispatcher()?);
        control = Some(
            thread::Builder::new()
                .name("window-lab-replay".into())
                .spawn(move || {
                    let _exit = exit;
                    replay(driver, id, rx)
                })
                .map_err(|error| oxiview::desktop::Error::OperationFailed(error.to_string()))?,
        );
        Ok(())
    })?;
    control
        .ok_or("no replay worker")?
        .join()
        .map_err(|_| "replay worker failed")?
}

struct Exit(EventLoopDispatcher);
impl Drop for Exit {
    fn drop(&mut self) {
        let _ = self.0.dispatch(|context| {
            let _ = context.request_exit();
        });
    }
}

fn replay(driver: HeadlessControl, id: WindowId, rx: mpsc::Receiver<Observation>) -> Result {
    let Observation::Frame(initial, targets) = rx.recv_timeout(WAIT)? else {
        return Err("no initial frame".into());
    };
    if initial != id {
        return Err("unexpected first window".into());
    }
    let targets = targets?;
    driver.wait_until_idle(id)?;
    driver.advance_by(SECOND + FRAME)?;
    // Force a queue round trip with an early timestamp so the current wait
    // expires and the scheduler arms its next virtual display opportunity.
    driver.activation_changed(id, true, Some(Duration::ZERO))?;
    driver.wait_until_idle(id)?;
    driver.advance_by(FRAME)?;
    if !matches!(rx.recv_timeout(WAIT)?, Observation::Tick(1)) {
        return Err("missing one-second host update".into());
    }
    if !matches!(rx.recv_timeout(WAIT)?, Observation::Frame(window, Ok(_)) if window == id) {
        return Err("deadline did not paint the original window".into());
    }
    let click = |point| -> Result {
        for down in [true, false] {
            driver.pointer_button(id, PointerButton::Primary, down, point, None)?;
        }
        driver.wait_until_idle(id)?;
        Ok(())
    };
    click(targets.wake)?;
    if !matches!(rx.recv_timeout(WAIT)?, Observation::Woke(1)) {
        return Err("background wake was lost".into());
    }
    exercise_editor(&driver, id, &targets, click)?;
    for (point, kind) in [
        (targets.open, FilePanelKind::Open),
        (
            targets.save,
            FilePanelKind::Save {
                suggested_name: Some("notes.txt".into()),
            },
        ),
    ] {
        click(point)?;
        let requests = driver.file_panel_requests(id)?;
        let [request] = requests.as_slice() else {
            return Err("missing panel request".into());
        };
        if request.kind != kind {
            return Err("wrong panel kind".into());
        }
        driver.file_panel_reply(id, request.id, Ok(None))?;
    }
    click(targets.new_window)?;
    let Observation::Frame(peer, Ok(_)) = rx.recv_timeout(WAIT)? else {
        return Err("second window did not render".into());
    };
    if peer == id {
        return Err("second window reused an identity".into());
    }
    driver.request_user_close(peer)?;
    driver.request_user_close(id)?;
    Ok(())
}

fn exercise_editor(
    driver: &HeadlessControl,
    id: WindowId,
    targets: &Targets,
    click: impl Fn(Point) -> Result,
) -> Result {
    for (point, secure) in [
        (targets.title, false),
        (targets.note, false),
        (targets.secure, true),
    ] {
        click(point)?;
        let input = driver.text_input_snapshot(id)?.ok_or("no focused editor")?;
        if input.secure != secure {
            return Err("secure field state mismatch".into());
        }
        if point == targets.note {
            driver.text_input(
                id,
                TextInputEvent {
                    session: input.session,
                    revision: input.revision,
                    sequence: input.acknowledged + 1,
                    timestamp: driver.now()?,
                    edit: TextInputEdit::Commit {
                        range: 0..input.text.len(),
                        text: "Window Lab • 中文 🦀".into(),
                        kind: TextCommitKind::Composition,
                    },
                },
            )?;
            driver.wait_until_idle(id)?;
        }
    }
    click(targets.copy)?;
    let requests = driver.clipboard_requests(id)?;
    let [
        ClipboardRequest::Write {
            id: clipboard,
            text,
        },
    ] = requests.as_slice()
    else {
        return Err("expected one clipboard write".into());
    };
    if text != "Window Lab • 中文 🦀" {
        return Err("clipboard text lost Unicode".into());
    }
    driver.clipboard_reply(id, *clipboard, Ok(ClipboardResponse::Written))?;
    Ok(())
}

#[test]
fn hosted_lab_virtual_clock_and_real_worker_complete_replay() -> Result {
    exercise()
}
