//! Applies deterministic desktop requests from the window thread and driver.
//! Clipboard contents are shared across windows; pending panels and drags are per window.

use super::{Driver, DriverError, Result, Window, live, window};
use oxiview_base::{Point, Rect};
use oxiview_platform::{
    ClipboardContents, DesktopCommand, DesktopError, DesktopEvent, DesktopRequest, DesktopResponse,
    DropAcceptance, DropPayload, FilePanelRequest, Menu, MenuItem, MenuItemId, OpenPanelKind,
    RequestId, WindowChrome, WindowEvent, WindowId, valid_title_bar_drag_regions,
};
use std::path::PathBuf;

const PANEL_BUSY: &str = "A panel is already open for this window";

#[derive(Default)]
pub(super) struct WindowDesktop {
    requests: Vec<DesktopRequest>,
    panel: Option<(RequestId, OpenPanelKind)>,
    drag: Option<(RequestId, DropPayload)>,
    menus: Vec<Menu>,
    drop_acceptance: DropAcceptance,
    chrome: WindowChrome,
    title_bar_drag_regions: Option<Vec<Rect>>,
}

pub(super) fn apply(w: &mut Window, clipboard: &mut ClipboardContents, request: DesktopRequest) {
    w.desktop.requests.push(request.clone());
    let DesktopRequest { id, command } = request;
    let result = match command {
        DesktopCommand::SetMenu(menus) => {
            let _span =
                tracing::debug_span!("platform.menu_sync", window_id = w.id.as_u64()).entered();
            w.desktop.menus = menus;
            Ok(DesktopResponse::Applied)
        }
        DesktopCommand::SetDropAcceptance(acceptance) => {
            w.desktop.drop_acceptance = acceptance;
            Ok(DesktopResponse::Applied)
        }
        DesktopCommand::SetWindowChrome(chrome) => {
            w.desktop.chrome = chrome;
            Ok(DesktopResponse::Applied)
        }
        DesktopCommand::SetTitleBarDragRegions(regions) => {
            if regions.as_deref().is_none_or(valid_title_bar_drag_regions) {
                w.desktop.title_bar_drag_regions = regions;
                Ok(DesktopResponse::Applied)
            } else {
                Err(DesktopError::Failed(
                    "title bar drag regions must have finite, ordered edges and finite extents"
                        .into(),
                ))
            }
        }
        DesktopCommand::ReadClipboard => {
            let _span =
                tracing::debug_span!("platform.clipboard", window_id = w.id.as_u64()).entered();
            Ok(DesktopResponse::Clipboard(clipboard.clone()))
        }
        DesktopCommand::WriteClipboard(contents) => {
            let _span =
                tracing::debug_span!("platform.clipboard", window_id = w.id.as_u64()).entered();
            *clipboard = contents;
            Ok(DesktopResponse::Applied)
        }
        DesktopCommand::OpenPanel(kind) => {
            if w.desktop.panel.is_some() || !w.file_panel_requests.is_empty() {
                Err(DesktopError::Failed(PANEL_BUSY.into()))
            } else {
                w.desktop.panel = Some((id, kind));
                return;
            }
        }
        DesktopCommand::BeginDrag(payload) => {
            if !has_drop_payload(&payload) {
                Err(DesktopError::Failed("drag payload is empty".into()))
            } else if w.desktop.drag.is_some() {
                Err(DesktopError::Failed("a drag is already active".into()))
            } else {
                w.desktop.drag = Some((id, payload));
                Ok(DesktopResponse::Applied)
            }
        }
    };
    w.enqueue(WindowEvent::Desktop(DesktopEvent::Response { id, result }));
}

pub(super) fn apply_file_panel(w: &mut Window, request: FilePanelRequest) {
    if w.desktop.panel.is_some() {
        w.enqueue(WindowEvent::FilePanel {
            id: request.id,
            result: Err(PANEL_BUSY.into()),
        });
    } else {
        // Legacy fixtures can queue multiple requests and reply out of order.
        w.file_panel_requests.push(request);
    }
}

fn has_drop_payload(payload: &DropPayload) -> bool {
    !payload.files.is_empty() || payload.text.is_some()
}

fn validate_drop_position(position: Point) -> Result<()> {
    if ![position.x(), position.y()].into_iter().all(f64::is_finite) {
        return Err(DriverError::Invalid("non-finite drop coordinates"));
    }
    Ok(())
}

fn enqueue_drop(w: &mut Window, position: Point, mut payload: DropPayload) -> bool {
    if !w.desktop.drop_acceptance.files {
        payload.files.clear();
    }
    if !w.desktop.drop_acceptance.text {
        payload.text = None;
    }
    if !has_drop_payload(&payload) {
        return false;
    }
    w.enqueue(WindowEvent::Desktop(DesktopEvent::Dropped {
        position,
        payload,
    }));
    true
}

impl Driver {
    /// Drains desktop requests observed on this window, in command order.
    /// Pending operations remain available for fixture completion.
    pub fn take_desktop_requests(&self, id: WindowId) -> Result<Vec<DesktopRequest>> {
        let mut state = self.shared.lock()?;
        let w = window(&mut state, id)?;
        live(w)?;
        Ok(std::mem::take(&mut w.desktop.requests))
    }

    /// Reads the currently applied chrome, including the default before any request.
    pub fn window_chrome(&self, id: WindowId) -> Result<WindowChrome> {
        let mut state = self.shared.lock()?;
        let w = window(&mut state, id)?;
        live(w)?;
        Ok(w.desktop.chrome)
    }

    /// Clones this window's drag region configuration before native clipping.
    pub fn title_bar_drag_regions(&self, id: WindowId) -> Result<Option<Vec<Rect>>> {
        let mut state = self.shared.lock()?;
        let w = window(&mut state, id)?;
        live(w)?;
        Ok(w.desktop.title_bar_drag_regions.clone())
    }

    /// Completes a pending desktop panel for this window. A folder fixture must
    /// have one path and a file fixture at least one path. Use `Ok(None)` for
    /// cancellation or an error for failure. Paths are taken as supplied.
    pub fn desktop_panel_reply(
        &self,
        id: WindowId,
        request: RequestId,
        result: std::result::Result<Option<Vec<PathBuf>>, DesktopError>,
    ) -> Result<()> {
        let mut state = self.shared.lock()?;
        let w = window(&mut state, id)?;
        live(w)?;
        let (_, kind) = w
            .desktop
            .panel
            .filter(|(id, _)| *id == request)
            .ok_or(DriverError::Invalid("unknown desktop panel request"))?;
        if let Ok(Some(paths)) = &result
            && (paths.is_empty() || (kind == OpenPanelKind::Folder && paths.len() != 1))
        {
            return Err(DriverError::Invalid("invalid desktop panel selection"));
        }
        w.desktop.panel = None;
        w.enqueue(WindowEvent::Desktop(DesktopEvent::Response {
            id: request,
            result: result.map(DesktopResponse::Panel),
        }));
        self.shared.changed.notify_all();
        Ok(())
    }

    /// Injects activation of an enabled item in this window's current menus.
    pub fn menu_activate(&self, id: WindowId, item: MenuItemId) -> Result<()> {
        let mut state = self.shared.lock()?;
        let w = window(&mut state, id)?;
        live(w)?;
        let enabled = w.desktop.menus.iter().flat_map(|menu| &menu.items).any(
            |entry| matches!(entry, MenuItem::Action { id, enabled: true, .. } if *id == item),
        );
        if !enabled {
            return Err(DriverError::Invalid("menu item is missing or disabled"));
        }
        w.enqueue(WindowEvent::Desktop(DesktopEvent::MenuActivated(item)));
        self.shared.changed.notify_all();
        Ok(())
    }

    /// Injects an incoming drop, delivering only accepted representations.
    /// If none are accepted, the window receives no event.
    pub fn drop_payload(&self, id: WindowId, position: Point, payload: DropPayload) -> Result<()> {
        validate_drop_position(position)?;
        let mut state = self.shared.lock()?;
        let w = window(&mut state, id)?;
        live(w)?;
        if enqueue_drop(w, position, payload) {
            self.shared.changed.notify_all();
        }
        Ok(())
    }

    /// Completes the pending drag for this source window and request.
    /// Use `None` to cancel. A destroyed target or a target that accepts no
    /// offered representations ends the drag without a drop. Unknown target
    /// identities and non-finite coordinates leave the drag pending.
    pub fn finish_drag(
        &self,
        source: WindowId,
        request: RequestId,
        target: Option<(WindowId, Point)>,
    ) -> Result<()> {
        let mut state = self.shared.lock()?;
        let window_index = |id| {
            state
                .windows
                .iter()
                .position(|w| w.id == id)
                .ok_or(DriverError::Invalid("unknown window"))
        };
        let source_index = window_index(source)?;
        let target = if let Some((id, position)) = target {
            validate_drop_position(position)?;
            Some((window_index(id)?, position))
        } else {
            None
        };

        let w = &mut state.windows[source_index];
        live(w)?;
        let (id, payload) = w
            .desktop
            .drag
            .take_if(|(id, _)| *id == request)
            .ok_or(DriverError::Invalid("unknown desktop drag request"))?;

        let dropped = target.is_some_and(|(target_index, position)| {
            let w = &mut state.windows[target_index];
            w.is_live() && enqueue_drop(w, position, payload)
        });
        state.windows[source_index].enqueue(WindowEvent::Desktop(DesktopEvent::DragEnded {
            id,
            dropped,
        }));
        self.shared.changed.notify_all();
        Ok(())
    }
}
