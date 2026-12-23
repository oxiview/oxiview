//! Win32 adapter for native desktop windows. HWNDs and the message pump live on
//! the process main thread. The window thread receives owned events and presents.

#![cfg_attr(
    windows,
    expect(
        unsafe_code,
        reason = "Win32 calls and callbacks stay inside the Windows adapter"
    )
)]

#[cfg(any(windows, test))]
mod desktop;
#[cfg(any(windows, test))]
mod endpoint;
#[cfg(any(windows, test))]
mod input;
#[cfg(windows)]
mod native;
#[cfg(any(windows, test))]
mod pixels;
#[cfg(windows)]
mod pump;
#[cfg(windows)]
pub use pixels::CpuSurface;
#[cfg(windows)]
pub use pump::WindowsPlatform;
