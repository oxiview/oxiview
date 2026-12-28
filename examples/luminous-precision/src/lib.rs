//! Native desktop showcase and deterministic headless verification for Luminous Precision.

mod app;
mod aurora_gpu;
mod compare_view;
mod gallery_view;
mod replay;
mod retained;
mod stage_view;

pub use replay::{exercise, render};
use std::time::Duration;

/// Errors from the UI tree, GPU pipeline, image encoder, or platform runner.
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Opens the native Luminous Precision showcase window at `1440 x 920` logical points.
///
/// # Errors
/// Returns the runner's initialization or window error.
pub fn native() -> Result<()> {
    oxiview::run_hosted(
        oxiview::WindowAttributes {
            title: "oxiview · Luminous Precision".into(),
            logical_size: app::SIZE,
            resize_timeout: Duration::from_millis(250),
        },
        |ctx, tree| app::Host::mount(Some(ctx), tree, false),
    )?;
    Ok(())
}
