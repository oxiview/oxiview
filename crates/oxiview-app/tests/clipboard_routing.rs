//! Verifies ManagedWindow clipboard consumption boundaries, EditMenuState publication,
//! and semantic EditAction routing on the headless platform.

use oxiview_app::{HostTurn, ManagedWindow, WindowHost, run_headless};
use oxiview_base::Size;
use oxiview_core::{
    Editable, FocusPolicy, TextStyle, TextSystem, UiTree, editable_text, node, text,
};
use oxiview_platform::{
    ClipboardRequest, ClipboardResponse, EditAction, EditMenuState, KeyCode, KeyModifiers,
    LogicalKey, PlatformCommand, RequestId, ShortcutPlatform, WindowAttributes, WindowEvent,
    WindowId,
};
use oxiview_platform_headless::{Driver, HeadlessPlatform, KeyAction, KeyTransition, WaitKind};
use oxiview_text::EditMode;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

struct RecordingHost {
    host_request: Option<ClipboardRequest>,
    forwarded_clipboard: Arc<Mutex<Vec<RequestId>>>,
    seen_event: mpsc::Sender<()>,
}

impl WindowHost for RecordingHost {
    fn event(
        &mut self,
        event: &WindowEvent,
        _tree: &mut UiTree,
        _turn: &mut HostTurn<'_>,
    ) -> Result<(), oxiview_window::Error> {
        if let WindowEvent::Clipboard { id, .. } = event
            && let Ok(mut forwarded) = self.forwarded_clipboard.lock()
        {
            forwarded.push(*id);
        }
        if matches!(event, WindowEvent::RedrawRequested) {
            let _ = self.seen_event.send(());
        }
        Ok(())
    }

    fn flush_platform(
        &mut self,
        _tree: &mut UiTree,
        _viewport: Size,
        commands: &mut Vec<PlatformCommand>,
    ) -> Result<(), oxiview_window::Error> {
        if let Some(request) = self.host_request.take() {
            commands.push(PlatformCommand::Clipboard(request));
        }
        Ok(())
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "an invalid fixture key transition fails the headless integration test"
)]
fn send_shortcut(
    driver: &Driver,
    window: WindowId,
    code: KeyCode,
    letter: &str,
    modifiers: KeyModifiers,
) {
    for pressed in [true, false] {
        driver
            .key_transition(
                window,
                KeyTransition {
                    code,
                    logical: LogicalKey::Character(letter.into()),
                    modifiers,
                    pressed,
                    repeat: false,
                    timestamp: None,
                },
            )
            .unwrap();
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "test driver failures panic to fail the headless integration test"
)]
fn sync_turn(driver: &Driver, window: WindowId, event_rx: &mpsc::Receiver<()>) {
    driver.request_redraw(window).unwrap();
    event_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    driver.wait_until_blocked(window, WaitKind::Event).unwrap();
}

#[expect(
    clippy::unwrap_used,
    reason = "assertions and driver operations panic to fail the headless integration test"
)]
fn drive_clipboard_scenario(
    driver: &Driver,
    window: WindowId,
    event_rx: &mpsc::Receiver<()>,
    host_req_id: RequestId,
    forwarded: &Arc<Mutex<Vec<RequestId>>>,
    editor_source: &Arc<Mutex<String>>,
) {
    sync_turn(driver, window, event_rx);

    // 1. Host's own RequestId(42) is queued and forwarded to WindowHost::event.
    let initial = driver.clipboard_requests(window).unwrap();
    assert_eq!(initial, vec![ClipboardRequest::Read { id: host_req_id }]);
    driver
        .clipboard_reply(
            window,
            host_req_id,
            Ok(ClipboardResponse::Read(Some("host-data".into()))),
        )
        .unwrap();
    sync_turn(driver, window, event_rx);
    assert_eq!(*forwarded.lock().unwrap(), vec![host_req_id]);

    // 2. Framework Paste on focused editor is consumed by UiTree and NOT forwarded to host.
    let mods = ShortcutPlatform::current().primary_modifier();
    send_shortcut(driver, window, KeyCode::KeyA, "a", mods);
    send_shortcut(driver, window, KeyCode::KeyV, "v", mods);
    sync_turn(driver, window, event_rx);
    let fw_reqs = driver.clipboard_requests(window).unwrap();
    assert_eq!(fw_reqs.len(), 1);
    let fw_id = fw_reqs[0].id();
    assert_ne!(fw_id, host_req_id);
    driver
        .clipboard_reply(
            window,
            fw_id,
            Ok(ClipboardResponse::Read(Some("pasted".into()))),
        )
        .unwrap();
    sync_turn(driver, window, event_rx);
    assert_eq!(editor_source.lock().unwrap().as_str(), "pasted");
    assert_eq!(*forwarded.lock().unwrap(), vec![host_req_id]);

    // 3. Tab to static selectable text publishes EditMenuState and responds to EditAction.
    driver
        .key(window, KeyCode::Tab, KeyAction::Press, None)
        .unwrap();
    driver
        .key(window, KeyCode::Tab, KeyAction::Release, None)
        .unwrap();
    sync_turn(driver, window, event_rx);
    assert_eq!(
        driver.edit_menu_state(window).unwrap(),
        EditMenuState {
            can_copy: false,
            can_select_all: true,
        }
    );
    driver.edit_action(window, EditAction::SelectAll).unwrap();
    sync_turn(driver, window, event_rx);
    assert_eq!(
        driver.edit_menu_state(window).unwrap(),
        EditMenuState {
            can_copy: true,
            can_select_all: true,
        }
    );
    driver.edit_action(window, EditAction::Copy).unwrap();
    sync_turn(driver, window, event_rx);
    let copy_reqs = driver.clipboard_requests(window).unwrap();
    assert!(matches!(
        copy_reqs.as_slice(),
        [ClipboardRequest::Write { text, .. }] if text == "static text"
    ));
    driver
        .clipboard_reply(window, copy_reqs[0].id(), Ok(ClipboardResponse::Written))
        .unwrap();
    sync_turn(driver, window, event_rx);
    assert_eq!(*forwarded.lock().unwrap(), vec![host_req_id]);
}

#[test]
fn managed_window_consumes_framework_clipboard_and_forwards_host_ids() {
    let forwarded = Arc::new(Mutex::new(Vec::new()));
    let forwarded_clone = forwarded.clone();
    let editor_source = Arc::new(Mutex::new(String::new()));
    let editor_source_clone = editor_source.clone();
    let host_req_id = RequestId(42);
    let viewport = Size::new(320.0, 200.0);

    let (platform, driver) = HeadlessPlatform::new(Duration::from_millis(16)).unwrap();
    let (ready_tx, ready_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();
    thread::scope(|scope| {
        let driver_handle = driver.clone();
        scope.spawn(move || {
            let window = ready_rx.recv().unwrap();
            let cleanup = driver_handle.clone();
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                drive_clipboard_scenario(
                    &driver_handle,
                    window,
                    &event_rx,
                    host_req_id,
                    &forwarded,
                    &editor_source,
                );
                driver_handle.request_user_close(window).unwrap();
            }));
            if let Err(panic) = outcome {
                let _ = cleanup.request_user_close(window);
                std::panic::resume_unwind(panic);
            }
        });

        run_headless(
            platform,
            WindowAttributes {
                title: "Clipboard Routing".into(),
                logical_size: viewport,
                resize_timeout: Duration::from_millis(100),
            },
            move || {
                let mut system = TextSystem::without_system_fonts();
                system
                    .register_font(
                        include_bytes!("../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec(),
                    )
                    .unwrap();
                let mut tree = UiTree::new().unwrap();
                tree.set_text_system(Rc::new(RefCell::new(system)));
                let style = TextStyle {
                    family: Some("Noto Sans".into()),
                    ..TextStyle::default()
                };
                let control = Editable::new("hello", EditMode::SingleLine);
                let source_sink = editor_source_clone.clone();
                let root_view = node()
                    .child(
                        editable_text(control.clone(), style.clone()).on_editor_commit(
                            move |committed, _, _| {
                                *source_sink.lock().unwrap() = committed.to_owned();
                            },
                        ),
                    )
                    .child(
                        text("static text", style)
                            .selectable(true)
                            .focusable(FocusPolicy::Tab),
                    );
                tree.mount(tree.root(), root_view).unwrap();
                let editor_id = control.node().unwrap();
                tree.focus(editor_id).unwrap();
                Ok(ManagedWindow::new(
                    tree,
                    viewport,
                    RecordingHost {
                        host_request: Some(ClipboardRequest::Read { id: host_req_id }),
                        forwarded_clipboard: forwarded_clone,
                        seen_event: event_tx,
                    },
                ))
            },
            |_, id, _| {
                ready_tx.send(id).unwrap();
                Ok(())
            },
        )
        .unwrap();
    });
}
