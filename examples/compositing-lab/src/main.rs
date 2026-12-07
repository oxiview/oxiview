//! Command-line entry point for Compositing Lab diagnostics.
#[cfg(any(target_os = "macos", test))]
mod distribution;
#[cfg(target_os = "macos")]
mod measurement;
#[cfg(target_os = "macos")]
mod scene;

use clap::Parser;
use std::process::ExitCode;

#[derive(Parser)]
#[command(about = "Measure native windowed and fullscreen presentation latency")]
struct Options {
    /// Run the phase-swept Metal latency measurement on the primary display.
    #[arg(long, required = true)]
    fullscreen_latency: bool,
    /// Number of measured inputs per stage (20 through 10000).
    #[arg(long, default_value_t = 120, value_parser = clap::value_parser!(u32).range(20..=10_000))]
    samples: u32,
    /// Write one JSON report to stdout.
    #[arg(long)]
    json: bool,
}

#[cfg(not(target_os = "macos"))]
fn run(_: Options) -> Result<bool, String> {
    Err("fullscreen Metal presentation latency requires macOS 14+".into())
}

#[cfg(target_os = "macos")]
#[expect(
    clippy::print_stdout,
    reason = "this command prints its measurement report"
)]
fn run(options: Options) -> Result<bool, String> {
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

#[expect(
    clippy::print_stderr,
    reason = "this command reports measurement errors"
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
    fn options_require_explicit_mode_and_bounded_sample_count() {
        for flag in ["-h", "--help"] {
            assert_eq!(
                Options::try_parse_from(["lab", flag]).err().unwrap().kind(),
                ErrorKind::DisplayHelp
            );
        }
        for args in [
            vec!["lab"],
            vec!["lab", "--json"],
            vec!["lab", "--headless"],
            vec!["lab", "--native-smoke"],
        ] {
            assert!(Options::try_parse_from(args).is_err());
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
