//! The opt-in self-drawn website. The canonical document remains available
//! until this application has produced a validated frame.
#[cfg(any(test, target_arch = "wasm32"))]
mod draw;

#[cfg(target_arch = "wasm32")]
/// WebGPU application entry point.
pub mod web;
