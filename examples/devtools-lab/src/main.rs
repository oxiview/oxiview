//! DevTools Lab — Linear Precision task board exercising M11 Developer Tools.
//!
//! Modes:
//! - `--headless`: deterministic multi-window Inspector, Chrome trace, replay, and hot-patch journey
//! - `--render [DIR]`: window-free CPU PNG export of task board and Inspector views
//! - `--native-smoke`: bounded macOS native window smoke test
//! - (no flags): interactive macOS window with Inspector (`Cmd+Alt+I`)

mod headless;
mod host;
mod model;
#[cfg(target_os = "macos")]
mod native;
mod render;
#[cfg(test)]
mod snapshot;
mod theme;
mod view;

use clap::Parser;
use std::{path::PathBuf, process::ExitCode};

pub(crate) type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

const DEFAULT_RENDER_DIR: &str = "target/xtask/devtools-lab-render";

#[derive(Parser)]
#[command(
    about = "Explore oxiview Developer Tools (Inspector, Signals, Chrome trace, Replay, Hot Patch). Without flags, opens the macOS task board."
)]
struct Options {
    /// Run the deterministic window-free full-journey verification.
    #[arg(long, group = "mode")]
    headless: bool,

    /// Under dx serve, verify a real visible source edit and its reversal without opening a window.
    #[cfg(feature = "hot-patch")]
    #[arg(long, requires = "headless")]
    live_hot_patch: bool,
    /// Export CPU review PNGs of the task board (Light/Dark) and Inspector views.
    #[arg(
        long,
        group = "mode",
        num_args = 0..=1,
        default_missing_value = DEFAULT_RENDER_DIR,
        value_name = "DIR"
    )]
    render: Option<PathBuf>,
    /// Exercise a visible macOS window and verify initial paint and idle settlement.
    #[arg(long, group = "mode")]
    native_smoke: bool,
}

fn run(options: Options) -> Result<()> {
    #[cfg(feature = "hot-patch")]
    if options.live_hot_patch {
        return headless::verify_live_hot_patch();
    }
    if options.headless {
        return headless::run();
    }
    if let Some(dir) = options.render {
        return render::export_pngs(&dir);
    }
    #[cfg(target_os = "macos")]
    {
        if options.native_smoke {
            native::smoke()
        } else {
            native::interactive()
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = options.native_smoke;
        Err(
            "Interactive and --native-smoke modes require macOS. Use --headless or --render on this platform."
                .into(),
        )
    }
}

#[expect(
    clippy::print_stderr,
    reason = "CLI entrypoint reports diagnostic errors to stderr"
)]
fn main() -> ExitCode {
    match run(Options::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("devtools-lab: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::error::ErrorKind;

    #[cfg(feature = "hot-patch")]
    #[test]
    fn live_hot_patch_requires_the_window_free_driver() {
        assert!(Options::try_parse_from(["devtools-lab", "--live-hot-patch"]).is_err());
        let live = Options::try_parse_from(["devtools-lab", "--headless", "--live-hot-patch"])
            .expect("explicit live headless mode");
        assert!(live.live_hot_patch && live.headless);
    }

    #[test]
    fn cli_modes_parse_and_stay_mutually_exclusive() {
        for flag in ["-h", "--help"] {
            let err = Options::try_parse_from(["devtools-lab", flag])
                .err()
                .expect("help flag should exit with DisplayHelp");
            assert_eq!(err.kind(), ErrorKind::DisplayHelp);
        }

        let plain = Options::try_parse_from(["devtools-lab"]).expect("plain args should parse");
        assert!(!plain.headless && plain.render.is_none() && !plain.native_smoke);

        let headless = Options::try_parse_from(["devtools-lab", "--headless"])
            .expect("--headless should parse");
        assert!(headless.headless);

        let render_default = Options::try_parse_from(["devtools-lab", "--render"])
            .expect("--render with default dir should parse");
        assert_eq!(
            render_default.render,
            Some(PathBuf::from(DEFAULT_RENDER_DIR))
        );

        let render_custom = Options::try_parse_from(["devtools-lab", "--render", "out/pngs"])
            .expect("--render with custom dir should parse");
        assert_eq!(render_custom.render, Some(PathBuf::from("out/pngs")));

        let smoke = Options::try_parse_from(["devtools-lab", "--native-smoke"])
            .expect("--native-smoke should parse");
        assert!(smoke.native_smoke);

        for invalid in [
            vec!["devtools-lab", "--headless", "--native-smoke"],
            vec!["devtools-lab", "--headless", "--render"],
            vec!["devtools-lab", "--render", "--native-smoke"],
        ] {
            assert!(
                Options::try_parse_from(invalid.clone()).is_err(),
                "expected conflict for {invalid:?}"
            );
        }
    }
}
