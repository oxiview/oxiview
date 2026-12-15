//! Built-in developer tools for oxiview: Inspector UI and protocol,
//! Chrome/Perfetto trace export, and versioned event recording.
//!
//! Context: `developer-tools`, role: `context` (`pure-domain = true`, see `xtask/layers.toml`).

pub mod inspector;
pub mod recording;
pub mod trace;
