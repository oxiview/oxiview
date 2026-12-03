//! Linear Precision's native desktop design reference and deterministic review entry points.
mod app;
mod art;
mod catalog;
mod components;
mod design;
mod extensions;
mod highlight;
mod i18n;
mod patterns;
mod replay;
mod shell;
mod snippets;
mod thumbnails;
mod ui;
pub use replay::{audit_chinese_pages, audit_pages, exercise, render};
use std::time::Duration;
/// Errors from the UI, image encoder, or platform runner.
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
/// Opens the native design reference window using a logical 1280 by 840 point viewport.
/// # Errors
/// Returns the runner's initialization or window error.
pub fn native() -> Result<()> {
    oxiview::run_hosted(
        oxiview::WindowAttributes {
            title: "Linear Precision — oxiview UI Design".into(),
            logical_size: app::SIZE,
            resize_timeout: Duration::from_millis(250),
        },
        |_, t| app::Host::mount(t, false),
    )?;
    Ok(())
}
