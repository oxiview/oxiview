//! Explicit browser builds and local verification, independent of desktop prerequisites.

mod evidence;

use crate::{check::Check, report::Status};
use std::{path::Path, process::Command};

#[derive(Clone, Copy, clap::ValueEnum)]
pub(crate) enum WebApp {
    WidgetGallery,
    LuminousPrecision,
}

impl WebApp {
    const fn package(self) -> &'static str {
        match self {
            Self::WidgetGallery => "widget-gallery",
            Self::LuminousPrecision => "luminous-precision",
        }
    }
}

#[derive(Clone, Copy, clap::Subcommand)]
pub(crate) enum Web {
    /// Export a static WebGPU example and its licenses.
    Build {
        #[arg(long)]
        release: bool,
        #[arg(long, value_enum, default_value_t = WebApp::WidgetGallery)]
        app: WebApp,
    },
    /// Run the release probes in a separate headless browser profile.
    Verify,
    /// Run the foreground release workload after desktop readiness confirmation.
    Smoke {
        #[arg(long)]
        release: bool,
    },
}

impl Check for Web {
    fn name(&self) -> &str {
        "web"
    }
    fn run(&self, root: &Path) -> (Status, String) {
        let confirmed = std::env::var("OXIVIEW_CONFIRMED").as_deref() == Ok("1");
        let (mode, app) = match *self {
            Self::Build { release, app } => (if release { "build" } else { "debug" }, app),
            Self::Verify => ("verify", WebApp::WidgetGallery),
            Self::Smoke { release: true } if confirmed => ("smoke", WebApp::WidgetGallery),
            Self::Smoke { .. } => {
                let message = "Use web smoke --release only after desktop readiness confirmation (OXIVIEW_CONFIRMED=1).";
                return (Status::Error, message.into());
            }
        };
        let result = Command::new("node")
            .args(["xtask/web/runner.mjs", mode, app.package()])
            .current_dir(root)
            .output();
        match result {
            Ok(out) => {
                let log = format!(
                    "{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
                let status = match out.status.code() {
                    Some(0) => Status::Pass,
                    Some(1) => Status::Fail,
                    _ => Status::Error,
                };
                if out.status.success() && matches!(mode, "verify" | "smoke") {
                    let path = root.join("target/xtask/web/report.json");
                    let evidence = std::fs::read_to_string(&path)
                        .map_err(|error| format!("Cannot read {}: {error}", path.display()))
                        .and_then(|report| evidence::validate(&report, mode == "smoke"));
                    if let Err(error) = evidence {
                        return (Status::Fail, format!("{log}\n{error}"));
                    }
                }
                (status, log)
            }
            Err(e) => (
                Status::Error,
                format!("Node.js is required for the optional web task: {e}"),
            ),
        }
    }
}
