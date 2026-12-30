//! Continuous native animation with live submission and on-screen frame rates.
#[cfg(any(target_os = "macos", test))]
mod cadence;
#[cfg(target_os = "macos")]
mod native;
mod scene;

use clap::Parser;
use std::{error::Error, process::ExitCode};

type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;
const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
const MAX_OBJECTS: u16 = 128;

#[derive(Parser)]
#[command(
    about = "Measure continuous native animation. Space pauses or resumes; Up/Down changes the moving-object count."
)]
struct Options {
    /// Number of moving objects (1 to 128).
    #[arg(long, default_value_t = 32, value_parser = clap::value_parser!(u16).range(1..=i64::from(MAX_OBJECTS)))]
    objects: u16,
    #[command(flatten)]
    timing: TimingOptions,
    /// Start the native animation in fullscreen.
    #[arg(long)]
    fullscreen: bool,
    /// Export CPU previews of two animation phases.
    #[arg(long, conflicts_with_all = ["measure", "fullscreen"])]
    headless: bool,
}

#[derive(clap::Args)]
struct TimingOptions {
    /// Measure this many seconds after one warm-up second, print results and exit.
    #[arg(long, value_name = "SECONDS", value_parser = clap::value_parser!(u16).range(1..=60))]
    measure: Option<u16>,
    /// Print the native measurement as JSON.
    #[arg(long, requires = "measure")]
    json: bool,
    /// Measure three sweeps of 0–16 overlapping glass panes. SECONDS applies per case.
    #[arg(long, requires_all = ["json", "measure"], conflicts_with_all = ["objects", "fullscreen", "headless"])]
    glass_sweep: bool,
    /// Per-pane blur algorithm for a glass sweep.
    #[arg(long, requires = "glass_sweep", value_enum, default_value = "exact")]
    glass_quality: scene::glass::Quality,
}

fn run(options: Options) -> Result<()> {
    if options.headless {
        return scene::export(options.objects);
    }
    #[cfg(target_os = "macos")]
    return native::run(options);
    #[cfg(not(target_os = "macos"))]
    Err("On-screen FPS requires the native macOS backend. Use --headless to render two animation phases.".into())
}

#[expect(
    clippy::print_stderr,
    reason = "this command reports its results and errors to the terminal"
)]
fn main() -> ExitCode {
    match run(Options::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("animation-fps: {error}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_quality_requires_a_sweep_and_defaults_to_exact() -> Result<()> {
        use scene::glass::Quality;
        let args = ["animation-fps", "--measure", "3", "--json"];
        let default = Options::try_parse_from(args.into_iter().chain(["--glass-sweep"]))?;
        assert_eq!(default.timing.glass_quality, Quality::Exact);
        assert!(
            Options::try_parse_from(args.into_iter().chain(["--glass-quality", "adaptive"]))
                .is_err()
        );
        for (name, quality) in [
            ("exact", Quality::Exact),
            ("adaptive", Quality::Adaptive),
            ("dual-kawase", Quality::DualKawase),
        ] {
            let options = Options::try_parse_from(args.into_iter().chain([
                "--glass-sweep",
                "--glass-quality",
                name,
            ]))?;
            assert_eq!(options.timing.glass_quality, quality);
            assert_eq!(quality.name(), name);
        }
        Ok(())
    }

    #[test]
    fn glass_sweep_requires_an_explicit_windowed_measurement() {
        let parse = |args: &[&str]| {
            Options::try_parse_from(
                ["animation-fps", "--glass-sweep"]
                    .into_iter()
                    .chain(args.iter().copied()),
            )
        };
        assert!(parse(&["--json", "--measure", "3"]).is_ok());
        for args in [
            &["--json"][..],
            &["--measure", "3"],
            &["--json", "--measure", "3", "--headless"],
            &["--json", "--measure", "3", "--fullscreen"],
            &["--json", "--measure", "3", "--objects", "128"],
        ] {
            assert!(parse(args).is_err());
        }
    }
}
