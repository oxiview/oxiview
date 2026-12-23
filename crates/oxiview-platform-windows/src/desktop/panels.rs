//! One outstanding panel per window across both request namespaces. An
//! asynchronous reply can leave the worker only while its window is live.

use oxiview_platform::{
    DesktopError, DesktopEvent, DesktopResponse, FilePanelRequest, OpenPanelKind, RequestId,
    WindowEvent,
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
};

#[derive(Clone)]
pub(super) enum Panel {
    Single(FilePanelRequest),
    Open(RequestId, OpenPanelKind),
}

pub(super) type Selection = Result<Option<Vec<PathBuf>>, String>;

impl Panel {
    fn reply(&self, result: Selection) -> WindowEvent {
        match self {
            Self::Single(request) => WindowEvent::FilePanel {
                id: request.id,
                result: result.map(|paths| paths.and_then(|mut paths| paths.pop())),
            },
            Self::Open(id, _) => WindowEvent::Desktop(DesktopEvent::Response {
                id: *id,
                result: result
                    .map(DesktopResponse::Panel)
                    .map_err(DesktopError::Failed),
            }),
        }
    }
}

#[derive(Default, Clone)]
pub(super) struct Panels(Arc<Mutex<Slot>>);

#[derive(Default)]
enum Slot {
    #[default]
    Available,
    Starting,
    Showing(usize),
    Retired,
}

impl Panels {
    #[cfg(windows)]
    pub(super) fn show(&self, request: Panel, emit: &Arc<dyn Fn(WindowEvent) + Send + Sync>) {
        if !self.start() {
            emit(request.reply(Err("a panel is already open for this window".into())));
            return;
        }
        let worker = self.clone();
        let send = emit.clone();
        let panel = request.clone();
        let spawned = std::thread::Builder::new()
            .name("oxiview-file-dialog".into())
            .spawn(move || {
                let result = super::dialog::pick(&panel, &worker);
                if worker.finish() {
                    send(panel.reply(result));
                }
            });
        if let Err(error) = spawned
            && self.finish()
        {
            emit(request.reply(Err(error.to_string())));
        }
    }

    #[cfg(windows)]
    pub(super) fn retire(&self) {
        self.retire_with(super::dialog::cancel);
    }

    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.0.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn start(&self) -> bool {
        let mut slot = self.slot();
        if !matches!(*slot, Slot::Available) {
            return false;
        }
        *slot = Slot::Starting;
        true
    }

    pub(super) fn attach(&self, target: usize) -> bool {
        let mut slot = self.slot();
        if !matches!(*slot, Slot::Starting) {
            return false;
        }
        *slot = Slot::Showing(target);
        true
    }

    pub(super) fn detach(&self) {
        let mut slot = self.slot();
        if matches!(*slot, Slot::Showing(_)) {
            *slot = Slot::Starting;
        }
    }

    fn finish(&self) -> bool {
        let mut slot = self.slot();
        if !matches!(*slot, Slot::Starting) {
            return false;
        }
        *slot = Slot::Available;
        true
    }

    fn retire_with(&self, post: impl FnOnce(usize)) {
        // Only an asynchronous notification runs under this lock. A worker cannot destroy the
        // cancellation target until the call returns, even if HWNDs recycle.
        let mut slot = self.slot();
        if let Slot::Showing(target) = std::mem::replace(&mut *slot, Slot::Retired) {
            post(target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxiview_platform::FilePanelKind;

    #[test]
    fn panel_owner_closed_before_show_suppresses_start_and_reply() {
        let panels = Panels::default();
        assert!(panels.start());
        let worker = panels.clone();
        let mut posted = false;
        panels.retire_with(|_| posted = true);
        assert!(!posted);
        assert!(!worker.attach(14));
        assert!(!worker.finish());
        assert!(!panels.start());
    }

    #[test]
    fn panel_busy_close_and_worker_lifetime_are_per_window() {
        let first = Panels::default();
        let second = Panels::default();
        assert!(first.start());
        assert!(!first.start());
        assert!(second.start());
        assert!(first.attach(12));
        assert!(second.attach(13));
        let mut cancellations = Vec::new();
        first.retire_with(|hwnd| cancellations.push(hwnd));
        first.retire_with(|hwnd| cancellations.push(hwnd));
        first.detach();
        second.detach();
        assert_eq!(cancellations, [12]);
        assert!(!first.finish());
        assert!(second.finish());
        assert!(second.start());
    }

    #[test]
    fn panel_same_id_replies_preserve_request_family_and_cancellation() {
        let id = RequestId(1);
        let file = Panel::Single(FilePanelRequest {
            id,
            kind: FilePanelKind::Open,
        });
        let multiple = Panel::Open(id, OpenPanelKind::MultipleFiles);
        assert_eq!(
            file.reply(Ok(None)),
            WindowEvent::FilePanel {
                id,
                result: Ok(None)
            }
        );
        let paths = vec![PathBuf::from("你好"), PathBuf::from("file")];
        assert!(matches!(
            multiple,
            Panel::Open(_, OpenPanelKind::MultipleFiles)
        ));
        assert_eq!(
            multiple.reply(Ok(Some(paths.clone()))),
            WindowEvent::Desktop(DesktopEvent::Response {
                id,
                result: Ok(DesktopResponse::Panel(Some(paths)))
            })
        );
    }
}
