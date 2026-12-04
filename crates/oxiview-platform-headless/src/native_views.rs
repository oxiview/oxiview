//! Window-free inspection of native airspace and responder transitions.

use super::{Driver, Result, window};
use oxiview_base::{NativeViewId, NativeViewKind, Rect};
use oxiview_platform::{NativeChildViewPlacement, WindowEvent, WindowId};

/// Last published state of one system view. Inspection does not retain its lease.
#[derive(Clone, Debug, PartialEq)]
pub struct NativeChildViewState {
    /// Stable system-view identity.
    pub id: NativeViewId,
    /// Backend content kind.
    pub kind: NativeViewKind,
    /// Full frame in logical window coordinates.
    pub frame: Rect,
    /// Visible portion of the frame.
    pub clip: Rect,
    /// Whether hit testing and display are enabled.
    pub visible: bool,
    /// Whether the system responder belongs to this view.
    pub focused: bool,
}

impl NativeChildViewState {
    pub(super) fn from_placement(
        p: &NativeChildViewPlacement,
        focus: Option<NativeViewId>,
    ) -> Self {
        let handle = p.lease.handle();
        Self {
            id: handle.id(),
            kind: handle.kind(),
            frame: p.frame,
            clip: p.clip,
            visible: p.visible,
            focused: p.visible && Some(handle.id()) == focus,
        }
    }
}

impl Driver {
    /// Inspects the current system-view frames in bottom-to-top order.
    pub fn native_child_views(&self, window_id: WindowId) -> Result<Vec<NativeChildViewState>> {
        Ok(window(&mut *self.shared.lock()?, window_id)?
            .native_views
            .clone())
    }
    /// Injects a responder transition for a native child through the normal input queue.
    pub fn native_view_focus(
        &self,
        window: WindowId,
        id: NativeViewId,
        focused: bool,
    ) -> Result<()> {
        self.inject(window, |_| WindowEvent::NativeViewFocusChanged {
            id,
            focused,
        })
    }
}
