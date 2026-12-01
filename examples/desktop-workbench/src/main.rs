//! Native project workbench and deterministic desktop replay.

mod app;
#[cfg(target_os = "macos")]
mod native_smoke;
mod preview;
mod replay;
#[cfg(test)]
mod snapshot;
mod view;

use app::{ThreadMode, Workspace};

type BoxError = Box<dyn std::error::Error + Send + Sync>;
type Result<T> = std::result::Result<T, BoxError>;

const USAGE: &str = "Usage: desktop-workbench [--shared] [--native-smoke] | --headless | --help";

#[expect(
    clippy::print_stdout,
    reason = "this command reports its results and errors to the terminal"
)]
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [arg] if arg == "--headless" => {
            for mode in [ThreadMode::Dedicated, ThreadMode::Shared] {
                println!("{}", replay::run(mode)?);
            }
        }
        [arg] if arg == "--help" || arg == "-h" => {
            println!("{USAGE}");
        }
        [] => native(ThreadMode::Dedicated)?,
        [arg] if arg == "--shared" => native(ThreadMode::Shared)?,
        [arg] if arg == "--native-smoke" => smoke(ThreadMode::Dedicated)?,
        [first, second]
            if (first == "--shared" && second == "--native-smoke")
                || (first == "--native-smoke" && second == "--shared") =>
        {
            smoke(ThreadMode::Shared)?;
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn native(mode: ThreadMode) -> Result<()> {
    oxiview::run_multi_window(Workspace::new(mode, None).windows())?;
    Ok(())
}

fn smoke(mode: ThreadMode) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        native_smoke::run(mode)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = mode;
        Err("Native Workbench smoke requires macOS".into())
    }
}
