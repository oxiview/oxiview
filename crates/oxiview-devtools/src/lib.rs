//! Built-in developer tools for oxiview: Chrome/Perfetto trace export,
//! versioned event recording, and future Inspector modules.
//!
//! Context: `developer-tools`, role: `context` (`pure-domain = true`, see `xtask/layers.toml`).

pub mod recording;
pub mod trace;
