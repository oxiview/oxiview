//! Platform port for main-thread window ownership and window-thread presentation.
//! Backends publish ordered per-window events and monotonic deadlines through
//! owned framework types. Cross-thread wakers coalesce notifications.

mod desktop;
mod dispatch;
mod editor;
mod frame_policy;
mod interface;
mod keyboard;
mod native_views;
pub use native_views::{NativeChildViewPlacement, NativeChildViews};

pub use desktop::*;
pub use dispatch::{EventLoopDispatcher, EventLoopQueue};
pub use editor::*;
pub use frame_policy::{FramePolicy, FramePolicyKind};
pub use interface::*;
pub use keyboard::{KeyCode, KeyModifiers, LogicalKey, ShortcutPlatform};
pub use oxiview_base::{LayerId, PointerCursor};

/// Platform failures in owned, platform-neutral terms.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A requested frame policy is unavailable; the active policy is unchanged.
    #[error("unsupported frame policy: {0:?}")]
    UnsupportedFramePolicy(FramePolicy),
    /// Window title, logical size, or resize timeout is invalid.
    #[error("invalid window attributes: {0}")]
    InvalidWindowAttributes(String),
    /// The window has already been destroyed.
    #[error("window has been destroyed")]
    WindowDestroyed,
    /// The event channel disconnected unexpectedly, before destruction delivery.
    #[error("window event channel disconnected")]
    EventChannelClosed,
    /// A resize token is stale, unknown, or belongs to another window.
    #[error("invalid resize token")]
    InvalidResizeToken,
    /// The platform could not complete an operation.
    #[error("platform operation failed: {0}")]
    OperationFailed(String),
    /// AppKit presentation must run on the process main thread.
    #[error("window presentation requires the main thread")]
    MainThreadRequired,
}
