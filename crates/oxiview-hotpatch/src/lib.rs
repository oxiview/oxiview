//! Isolated `subsecond` hot-patching adapter (`developer-tools` context, `adapter` role).
//!
//! Connects to a local `dx serve --hotpatch` devserver over WebSocket, decodes
//! messages through an owned anti-corruption mirror, gates jump-table
//! application on matching `pid` and `build_id`, and notifies registered window
//! listeners. No `subsecond`, `subsecond_types`, or `tungstenite` types cross
//! the public boundary ([ADR-0075](../../docs/adr/0075-subsecond-hot-patching-adapter.md)).

#![expect(
    unsafe_code,
    reason = "Applies verified subsecond jump tables from the local dx devserver; see ADR-0075."
)]

mod protocol;
mod session;

pub use protocol::{
    BUILD_ID_ENV, DEVSERVER_IP_ENV, DEVSERVER_PORT_ENV, HotReloadPatch, ParsedDevserverMessage,
    build_ws_uri, parse_message,
};
pub use session::{
    HotPatchSession, PatchListenerGuard, connect_from_env, hot_call, on_patch, simulate_patch,
};

/// Top-level error alias following workspace crate error conventions.
pub type Error = HotPatchError;

/// Errors produced by the hot-patching adapter.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HotPatchError {
    /// The devserver IP or port environment variables did not form a valid socket address.
    #[error("invalid hot-patch devserver endpoint: {0}")]
    InvalidEndpoint(String),
    /// `DIOXUS_BUILD_ID` was present but could not be parsed as an unsigned 64-bit integer.
    #[error("invalid hot-patch build id: {0}")]
    InvalidBuildId(String),
    /// A WebSocket text frame could not be decoded as a devserver message.
    #[error("malformed devserver message: {0}")]
    MalformedMessage(String),
    /// A jump table targeted a different process identifier than this running binary.
    #[error("jump table pid mismatch: expected {expected}, got {actual:?}")]
    PidMismatch {
        /// Running process identifier.
        expected: u32,
        /// Target process identifier carried in the patch message.
        actual: Option<u32>,
    },
    /// A jump table targeted a different build identifier than this running binary.
    #[error("jump table build id mismatch: expected {expected}, got {actual:?}")]
    BuildIdMismatch {
        /// Running build identifier.
        expected: u64,
        /// Target build identifier carried in the patch message.
        actual: Option<u64>,
    },
    /// Applying a verified jump table failed.
    #[error("failed to apply hot patch: {0}")]
    ApplyFailed(String),
    /// The background devserver listener thread could not be spawned.
    #[error("failed to spawn hot-patch worker thread: {0}")]
    ThreadSpawnFailed(String),
}

#[cfg(test)]
mod tests;
