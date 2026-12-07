//! Interactive Compositing Lab, window-free replay, and measured presentation diagnostics.

mod app;
mod chrome;
#[cfg(any(target_os = "macos", test))]
mod distribution;
mod drawing;
#[cfg(test)]
mod drawing_tests;
mod game;
#[cfg(target_os = "macos")]
mod measurement;
mod minerals;
#[cfg(target_os = "macos")]
mod native;
mod pages;
mod probe;
mod replay;
#[cfg(target_os = "macos")]
mod scene;
#[cfg(test)]
mod snapshot;
mod video;
mod viewport;

use clap::Parser;
use std::process::ExitCode;
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
fn app_error(e: impl std::fmt::Display) -> oxiview::window::Error {
    oxiview::window::Error::Application(e.to_string())
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "clap parses the three mutually exclusive mode flags and the latency output flag"
)]
#[derive(Parser)]
#[command(
    about = "Explore GPU layers, independent underlays and native video. Without flags, open the macOS lab."
)]
struct Options {
    /// Replay the three modes on a deterministic virtual display.
    #[arg(long, group = "mode", conflicts_with_all=["samples","json"])]
    headless: bool,
    /// Exercise a visible macOS window and check Metal presentation and idle.
    #[arg(long, group = "mode", conflicts_with_all=["samples","json"])]
    native_smoke: bool,
    /// Run the phase-swept Metal latency measurement on the primary display.
    #[arg(long, group = "mode")]
    fullscreen_latency: bool,
    /// Number of measured inputs per stage (20 through 10000).
    #[arg(long, requires="fullscreen_latency", default_value_t = 120, value_parser = clap::value_parser!(u32).range(20..=10_000))]
    samples: u32,
    /// Write one JSON latency report to stdout.
    #[arg(long, requires = "fullscreen_latency")]
    json: bool,
}

#[cfg(target_os = "macos")]
#[expect(
    clippy::print_stdout,
    reason = "this command prints its measurement report"
)]
fn latency(options: Options) -> std::result::Result<bool, String> {
    let report = measurement::run(options.samples)?;
    let output = if options.json {
        serde_json::to_string(&report)
    } else {
        serde_json::to_string_pretty(&report)
    }
    .map_err(|e| e.to_string())?;
    println!("{output}");
    Ok(report.pass)
}

fn run(options: Options) -> Result<bool> {
    if options.headless {
        replay::run()?;
        return Ok(true);
    }
    #[cfg(target_os = "macos")]
    {
        if options.fullscreen_latency {
            return Ok(latency(options)?);
        }
        if options.native_smoke {
            native::smoke()?;
        } else {
            native::interactive()?;
        }
        Ok(true)
    }
    #[cfg(not(target_os = "macos"))]
    {
        if options.fullscreen_latency {
            return Err("fullscreen Metal presentation latency requires macOS 14+".into());
        }
        Err("The native Compositing Lab requires macOS. Use --headless on this platform.".into())
    }
}

#[expect(
    clippy::print_stderr,
    reason = "this command reports diagnostic errors"
)]
fn main() -> ExitCode {
    match run(Options::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("compositing-lab: {error}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::error::ErrorKind;
    #[test]
    fn modes_and_latency_options_are_exclusive() {
        for flag in ["-h", "--help"] {
            assert_eq!(
                Options::try_parse_from(["lab", flag]).err().unwrap().kind(),
                ErrorKind::DisplayHelp
            );
        }
        for args in [
            vec!["lab"],
            vec!["lab", "--headless"],
            vec!["lab", "--native-smoke"],
        ] {
            assert!(Options::try_parse_from(args).is_ok());
        }
        for args in [
            vec!["--json"],
            vec!["--samples", "20"],
            vec!["--headless", "--json"],
            vec!["--native-smoke", "--samples", "120"],
            vec!["--native-smoke", "--fullscreen-latency"],
            vec!["--headless", "--fullscreen-latency"],
            vec!["--headless", "--native-smoke"],
        ] {
            assert!(
                Options::try_parse_from(std::iter::once("lab").chain(args.iter().copied()))
                    .is_err(),
                "{args:?}"
            );
        }
        assert_eq!(
            Options::try_parse_from(["lab", "--fullscreen-latency"])
                .unwrap()
                .samples,
            120
        );
        for n in ["19", "20", "10000", "10001", "-1", "nan"] {
            let parsed =
                Options::try_parse_from(["lab", "--fullscreen-latency", "--samples", n, "--json"]);
            assert_eq!(parsed.is_ok_and(|o| o.json), matches!(n, "20" | "10000"));
        }
    }
}
