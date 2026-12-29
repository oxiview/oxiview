//! Linear Precision's native desktop design reference and deterministic review entry points.
mod app;
mod art;
mod catalog;
mod components;
mod compositing;
// The two showcases exercise the same mesh, shader, independent presenter and transport.
mod design;
mod devtools;
#[path = "../../compositing-lab/src/drawing.rs"]
mod drawing;
mod extensions;
#[path = "../../compositing-lab/src/game.rs"]
mod game;
mod highlight;
mod i18n;
#[path = "../../compositing-lab/src/minerals.rs"]
mod minerals;
#[cfg(target_os = "macos")]
mod native;
mod patterns;
mod replay;
mod shell;
mod snippets;
mod thumbnails;
mod ui;
#[path = "../../compositing-lab/src/video.rs"]
mod video;
#[path = "../../compositing-lab/src/viewport.rs"]
mod viewport;
pub use replay::{audit_chinese_pages, audit_pages, exercise, render, render_catalog};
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
        |ctx, t| app::Host::mount(Some(ctx), t, false),
    )?;
    Ok(())
}

/// Runs the bounded native macOS smoke test across the live 3D & External showcase pages.
/// # Errors
/// Returns an error on non-macOS platforms or when a live page or idle exit check fails.
pub fn native_smoke() -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        native::smoke()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("Native smoke requires macOS and a visible desktop.".into())
    }
}
