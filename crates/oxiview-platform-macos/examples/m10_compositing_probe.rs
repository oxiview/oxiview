//! Unattended native underlay, system-view compositing and playback probe.

use std::process::ExitCode;

#[expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the diagnostic CLI reports usage and measurement results"
)]
fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] || args == ["-h"] {
        println!("Use --run for the native underlay and player probe (30-second process limit).");
        return ExitCode::SUCCESS;
    }
    if args != ["--run"] {
        eprintln!("Expected --run or --help.");
        return ExitCode::FAILURE;
    }
    match run() {
        Ok(()) => {
            println!(
                "Underlay cadence, idle UI, player clipping, live resize, Tab handoff, and HEVC playback passed."
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("M10 compositing probe failed. {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "macos")]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    use std::{sync::mpsc, thread, time::Duration};
    let (done, stop) = mpsc::channel::<()>();
    let watchdog = thread::Builder::new()
        .name("m10-compositing-watchdog".into())
        .spawn(move || {
            if stop.recv_timeout(Duration::from_secs(30)) == Err(mpsc::RecvTimeoutError::Timeout) {
                std::process::exit(1);
            }
        })?;
    let result = oxiview_platform_macos::diagnostic_m10_compositing_probe();
    drop(done);
    watchdog.join().map_err(|_| "watchdog unwound")?;
    Ok(result?)
}

#[cfg(not(target_os = "macos"))]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    Err("requires macOS".into())
}
