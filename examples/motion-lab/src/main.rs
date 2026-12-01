//! Motion Lab exercises retained desktop motion with native and headless presenters.

mod app;
#[cfg(target_os = "macos")]
mod native;
mod probe;
mod replay;
mod view;

#[cfg(test)]
mod snapshot;

use oxiview_window::Error;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

const HELP: &str = "Motion Lab
Usage: motion-lab [--headless | --native-smoke | --help]

Without flags, open the interactive macOS window.
  --headless      Replay pointer and keyboard input on a deterministic CPU window
  --native-smoke  Exercise a visible macOS window and check Metal presentation
  --help, -h      Show this help
";

fn app_error(error: impl std::fmt::Display) -> Error {
    Error::Application(error.to_string())
}

#[expect(
    clippy::print_stdout,
    reason = "this command reports its results and errors to the terminal"
)]
fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next();
    if args.next().is_some() {
        return Err("Expected at most one argument. See --help.".into());
    }
    match mode.as_deref().and_then(|value| value.to_str()) {
        None if mode.is_none() => interactive(),
        Some("--headless") => {
            replay::run(replay::Scenario::Full)?;
            Ok(())
        }
        Some("--native-smoke") => native_smoke(),
        Some("--help" | "-h") => {
            print!("{HELP}");
            Ok(())
        }
        _ => Err("Unknown argument. See --help.".into()),
    }
}

fn interactive() -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        oxiview_app::run_macos(
            oxiview_platform_macos::MacOsPlatform::default().with_metal_drawables(),
            view::attributes(),
            || app::Lab::new(None),
        )?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    Err("The native Motion Lab requires macOS. Use --headless on this platform.".into())
}

fn native_smoke() -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        native::run()
    }
    #[cfg(not(target_os = "macos"))]
    Err("Native smoke requires macOS and a visible desktop.".into())
}
