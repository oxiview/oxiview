//! Geometry and responder state synchronized with a window presentation.

use oxiview_base::{NativeViewId, NativeViewLease, Rect};
use std::sync::Arc;

/// One exclusive mount. Backends retain its lease until the child is detached.
#[derive(Clone, Debug, PartialEq)]
pub struct NativeChildViewPlacement {
    /// Shared ownership of this mount across the window and platform threads.
    pub lease: Arc<NativeViewLease>,
    /// Full child frame in top-left window points, before clipping.
    pub frame: Rect,
    /// Visible rectangle in the same coordinates, intersected with the frame.
    pub clip: Rect,
    /// Whether this view participates in display and hit testing.
    pub visible: bool,
}

/// Bottom-to-top system view placements and logical responder for one UI frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NativeChildViews {
    /// Ordered child views.
    pub placements: Vec<NativeChildViewPlacement>,
    /// Native child with logical focus, if any.
    pub focused: Option<NativeViewId>,
}
