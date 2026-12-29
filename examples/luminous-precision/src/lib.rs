//! Desktop and WebGPU showcase with deterministic headless verification for Luminous Precision.

mod app;
#[cfg_attr(target_arch = "wasm32", path = "aurora_web.rs")]
mod aurora_gpu;
mod compare_view;
mod gallery_view;
#[cfg(not(target_arch = "wasm32"))]
mod replay;
mod retained;
mod stage_view;

#[cfg(target_arch = "wasm32")]
pub mod web;

#[cfg(not(target_arch = "wasm32"))]
pub use replay::{exercise, render};

/// Errors from the UI tree, GPU pipeline, image encoder, or platform runner.
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Opens the native Luminous Precision showcase window at `1440 x 920` logical points.
///
/// # Errors
/// Returns the runner's initialization or window error.
#[cfg(not(target_arch = "wasm32"))]
pub fn native() -> Result<()> {
    oxiview::run_hosted(
        oxiview::WindowAttributes {
            title: "oxiview · Luminous Precision".into(),
            logical_size: app::SIZE,
            resize_timeout: std::time::Duration::from_millis(250),
        },
        |_, tree| app::Host::mount(tree, app::Mode::Interactive),
    )?;
    Ok(())
}
