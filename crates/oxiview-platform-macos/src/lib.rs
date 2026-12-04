//! Native AppKit platform, requiring macOS 14 or later.
//!
//! AppKit and layer attachment stay on the process main thread. Endpoints carry
//! synchronized queues and owning handles to the window thread. Native calls and
//! Objective-C callback boundaries are confined to the adapters.

#[cfg(target_os = "macos")]
#[expect(
    unsafe_code,
    reason = "AppKit, Core Foundation, and Metal calls stay inside this native adapter."
)]
mod macos;
#[cfg(all(target_os = "macos", feature = "diagnostics"))]
pub use macos::MetalDisplayUpdate;
#[cfg(all(target_os = "macos", feature = "diagnostics"))]
pub use macos::diagnostic_m5_input_probe;
#[cfg(all(target_os = "macos", feature = "diagnostics"))]
pub use macos::diagnostic_m6_input_probe;
#[cfg(all(target_os = "macos", feature = "diagnostics"))]
pub use macos::diagnostic_m9_desktop_probe;
#[cfg(all(target_os = "macos", feature = "diagnostics"))]
pub use macos::diagnostic_m10_compositing_probe;
#[cfg(target_os = "macos")]
pub use macos::{MacOsControl, MacOsPlatform, MetalTiming};
