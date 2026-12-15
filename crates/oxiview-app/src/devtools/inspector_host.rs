//! Inspector window host: mounts [`InspectorView`], bridges snapshots/commands,
//! and handles native file-panel saves for Chrome traces and `.oxirec.json` recordings.

use super::InspectorEndpoint;
use crate::{
    AppWindow,
    host::{HostTurn, ManagedWindow, WindowHost, ui_error},
};
use oxiview_base::Size;
use oxiview_core::UiTree;
use oxiview_devtools::inspector::{
    InspectorCallbacks, InspectorCommand, InspectorSnapshot, InspectorView,
};
use oxiview_platform::{
    FilePanelKind, FilePanelRequest, PlatformCommand, RequestId, SystemAppearance,
    SystemPreferences, WindowAttributes, WindowEvent,
};
use oxiview_reactive::{Signal, signal};
use oxiview_style::AppearanceMode;
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::atomic::Ordering};

#[cfg(test)]
pub(super) struct TestInspectorProbe {
    pub(super) inspector_ui: std::sync::Mutex<Option<oxiview_core::InspectSnapshot>>,
    pub(super) received_snapshot: std::sync::Mutex<Option<InspectorSnapshot>>,
}

#[cfg(test)]
static TEST_PROBE: std::sync::OnceLock<
    std::sync::Mutex<Option<std::sync::Arc<TestInspectorProbe>>>,
> = std::sync::OnceLock::new();

#[cfg(test)]
pub(super) fn set_test_probe(probe: Option<std::sync::Arc<TestInspectorProbe>>) {
    let lock = TEST_PROBE.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        *guard = probe;
    }
}

#[cfg(test)]
fn active_test_probe() -> Option<std::sync::Arc<TestInspectorProbe>> {
    TEST_PROBE
        .get()
        .and_then(|lock| lock.lock().ok().and_then(|guard| guard.clone()))
}

const EXPORT_REQUEST_BASE: u64 = 0x00DE_F800;

struct PendingExport {
    suggested_name: String,
    payload: String,
}

pub(super) struct InspectorHost {
    snapshot: Signal<InspectorSnapshot>,
    appearance: Signal<AppearanceMode>,
    export_status: Signal<Option<String>>,
    endpoint: InspectorEndpoint,
    pending_exports: Rc<RefCell<Vec<PendingExport>>>,
    inflight_exports: HashMap<RequestId, String>,
    next_request_id: u64,
}

pub(super) fn build_inspector_window(
    config: WindowAttributes,
    initial_snapshot: InspectorSnapshot,
    endpoint: InspectorEndpoint,
) -> AppWindow {
    let logical_size = config.logical_size;
    AppWindow::try_new(config, move |context| {
        if let Ok(mut slot) = endpoint.inspector_waker.lock() {
            *slot = Some(context.waker());
        }
        let mut tree = UiTree::new().map_err(ui_error)?;
        let snapshot = signal(initial_snapshot)
            .map_err(|e| oxiview_window::Error::Application(e.to_string()))?;
        let appearance = signal(AppearanceMode::Light)
            .map_err(|e| oxiview_window::Error::Application(e.to_string()))?;
        let export_status = signal::<Option<String>>(None)
            .map_err(|e| oxiview_window::Error::Application(e.to_string()))?;

        let pending_exports: Rc<RefCell<Vec<PendingExport>>> = Rc::new(RefCell::new(Vec::new()));
        let cmd_tx = endpoint.command_tx.clone();
        let target_waker = endpoint.target_waker.clone();
        let export_queue = Rc::clone(&pending_exports);
        let inspector_waker = context.waker();

        let callbacks = InspectorCallbacks::new(
            move |cmd| {
                let _ = cmd_tx.send(cmd);
                let _ = target_waker.wake();
            },
            move |json| {
                export_queue.borrow_mut().push(PendingExport {
                    suggested_name: "oxiview-trace.json".to_owned(),
                    payload: json,
                });
                let _ = inspector_waker.wake();
            },
        );

        let view = InspectorView::new(snapshot)
            .appearance(appearance)
            .export_status(export_status)
            .callbacks(callbacks)
            .view();
        let root = tree.root();
        tree.mount(root, view).map_err(ui_error)?;

        let _ = endpoint.command_tx.send(InspectorCommand::RequestSnapshot);
        let _ = endpoint.target_waker.wake();

        let host = InspectorHost {
            snapshot,
            appearance,
            export_status,
            endpoint,
            pending_exports,
            inflight_exports: HashMap::new(),
            next_request_id: EXPORT_REQUEST_BASE,
        };
        Ok(ManagedWindow::new(tree, logical_size, host))
    })
}

impl WindowHost for InspectorHost {
    fn preferences_changed(
        &mut self,
        _tree: &mut UiTree,
        _viewport: Size,
        preferences: SystemPreferences,
    ) -> Result<(), oxiview_window::Error> {
        let mode = match preferences.appearance {
            Some(SystemAppearance::Dark) => AppearanceMode::Dark,
            _ => AppearanceMode::Light,
        };
        let _ = self.appearance.set_if_changed(mode);
        Ok(())
    }

    fn event(
        &mut self,
        event: &WindowEvent,
        _tree: &mut UiTree,
        _turn: &mut HostTurn<'_>,
    ) -> Result<(), oxiview_window::Error> {
        if let Ok(mut slot) = self.endpoint.snapshot_slot.lock()
            && let Some(next) = slot.take()
        {
            #[cfg(test)]
            if let Some(probe) = active_test_probe()
                && let Ok(mut guard) = probe.received_snapshot.lock()
            {
                *guard = Some(next.clone());
            }
            let _ = self.snapshot.set_if_changed(next);
        }

        while let Ok(recording) = self.endpoint.export_rx.try_recv() {
            match recording.to_json() {
                Ok(json) => {
                    self.pending_exports.borrow_mut().push(PendingExport {
                        suggested_name: "session.oxirec.json".to_owned(),
                        payload: json,
                    });
                }
                Err(error) => {
                    let _ = self
                        .export_status
                        .set(Some(format!("Serialize failed: {error}")));
                }
            }
        }

        if let WindowEvent::FilePanel { id, result } = event
            && let Some(payload) = self.inflight_exports.remove(id)
        {
            let status = match result {
                Ok(Some(path)) => match std::fs::write(path, payload) {
                    Ok(()) => format!("Saved {}", path.display()),
                    Err(error) => format!("Write failed: {error}"),
                },
                Ok(None) => "Export cancelled".to_owned(),
                Err(error) => format!("Panel failed: {error}"),
            };
            let _ = self.export_status.set(Some(status));
        }

        Ok(())
    }

    fn flush_platform(
        &mut self,
        _tree: &mut UiTree,
        _viewport: Size,
        commands: &mut Vec<PlatformCommand>,
    ) -> Result<(), oxiview_window::Error> {
        if self.endpoint.close.swap(false, Ordering::AcqRel) {
            commands.push(PlatformCommand::Close);
            return Ok(());
        }

        let exports: Vec<PendingExport> = self.pending_exports.borrow_mut().drain(..).collect();
        for export in exports {
            let id = RequestId(self.next_request_id);
            self.next_request_id = self.next_request_id.saturating_add(1);
            self.inflight_exports.insert(id, export.payload);
            commands.push(PlatformCommand::FilePanel(FilePanelRequest {
                id,
                kind: FilePanelKind::Save {
                    suggested_name: Some(export.suggested_name),
                },
            }));
        }
        Ok(())
    }

    fn frame_submitted(&mut self, tree: &UiTree, _frame: oxiview_window::FrameSubmission) {
        #[cfg(test)]
        if let Some(probe) = active_test_probe()
            && let Ok(mut guard) = probe.inspector_ui.lock()
        {
            *guard = Some(tree.inspect(oxiview_core::InspectOptions::default()));
        }
        #[cfg(not(test))]
        let _ = tree;
    }

    fn destroyed(&mut self, _tree: &mut UiTree) {
        self.endpoint.open.store(false, Ordering::Release);
        let _ = self
            .endpoint
            .command_tx
            .send(InspectorCommand::Highlight(None));
        let _ = self
            .endpoint
            .command_tx
            .send(InspectorCommand::SetPickMode(false));
        let _ = self.endpoint.target_waker.wake();
    }
}
