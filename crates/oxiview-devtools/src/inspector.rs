//! In-process Linear Precision Inspector UI and cross-thread snapshot protocol.
//!
//! [`InspectorSnapshot`] and [`InspectorCommand`] are plain data (`Send + Sync`), so the
//! Inspector runs on its own window thread without borrowing the target window's `UiTree`
//! or reactive runtime ([ADR-0074](../../../docs/adr/0074-cross-thread-inspector-by-snapshot.md)).

mod elements;
mod performance;
mod protocol;
mod recording;
mod signals;
mod theme;
mod view;

pub use protocol::{InspectorCommand, InspectorSnapshot, InspectorTab};
pub use theme::{INSPECTOR_THEME, install_theme};
pub use view::{InspectorCallbacks, InspectorView};

#[cfg(test)]
#[path = "inspector/tests.rs"]
mod tests;
