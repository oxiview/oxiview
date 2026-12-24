//! Stable launcher and maintenance entry point. Select behavior by installed basename.
#![cfg_attr(windows, windows_subsystem = "windows")]
use oxiview_windows_installer::{Error, run_maintenance};
use std::process::ExitCode;

fn main() -> ExitCode {
    match run_maintenance(std::env::args_os().skip(1)) {
        Ok(outcome) => {
            if outcome.pending_cleanup {
                report("cleanup deferred or user-modified files preserved");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            report(&error.to_string());
            ExitCode::from(match error {
                Error::Cancelled => 2,
                Error::Busy => 3,
                Error::Usage => 4,
                Error::NeedsRepair(_) => 5,
                _ => 1,
            })
        }
    }
}

fn report(message: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr().lock(), "oxiview maintenance: {message}");
}
