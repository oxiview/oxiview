//! Local engineering task entry point for oxiview.

mod bench;
mod check;
mod deps;
mod docs;
mod fmt;
mod hooks;
#[cfg(test)]
mod house_style_tests;
mod perf_report;
mod report;
mod scaffold;
mod snapshot;
mod style;
mod targets;
mod test_runner;
mod web;

use std::{path::Path, process::ExitCode};

use check::{Check, CommandCheck, execute};
use clap::{Parser, Subcommand};
use report::{CheckResult, Report};

#[derive(Parser)]
#[command(about = "Local engineering verification for oxiview")]
struct Cli {
    /// Print only the JSON report to stdout.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Task,
}

#[derive(Subcommand)]
enum Task {
    /// Build WebGPU examples or exercise Widget Gallery.
    #[command(subcommand)]
    Web(web::Web),
    /// Format code.
    Fmt {
        /// Check without modifying files.
        #[arg(long)]
        check: bool,
    },
    /// Run strict Clippy checks.
    Lint,
    /// Check cross-platform compilation and Clippy lints for non-host targets.
    Targets,
    /// Run workspace tests, including missing-glyph and rendered text contrast audits.
    Test,
    /// Check dependency direction, licenses, advisories, and sources.
    Deps,
    /// Check structural, naming, architecture, observability, and .oxi style invariants.
    Style {
        /// Restrict checks to these workspace packages. Defaults to the whole workspace.
        #[arg(short, long = "package", value_name = "NAME")]
        packages: Vec<String>,
    },
    /// Review or explicitly accept pixel snapshots (modifies baseline files).
    Snapshot {
        /// List pending snapshots.
        #[arg(long, required_unless_present = "accept", conflicts_with = "accept")]
        review: bool,
        /// Accept a name, crate/name, or all.
        #[arg(long)]
        accept: Option<String>,
    },
    /// Run all checks after environment validation, then summarize results.
    Verify {
        /// Add performance benchmarks after ordinary verification.
        #[arg(long)]
        full: bool,
    },
    /// Run benchmarks and compare this machine's performance baseline.
    Bench {
        /// Run only the eight M2 layout and UI tree workloads without opening a native window.
        #[arg(long)]
        m2: bool,
        /// Run only the four M3 reactive and component workloads without opening a native window.
        #[arg(long, conflicts_with = "m2")]
        m3: bool,
        /// Run only the four M4 text workloads without opening a native window.
        #[arg(long, conflicts_with_all = ["m2", "m3"])]
        m4: bool,
        /// Run the M5 focus, Action and theme workloads without a native window.
        #[arg(long, conflicts_with_all = ["m2", "m3", "m4"])]
        m5: bool,
        /// Run the three M6 editing workloads without a native window.
        #[arg(long, conflicts_with_all = ["m2", "m3", "m4", "m5"])]
        m6: bool,
        /// Run the three M7 scrolling workloads without opening a native window.
        #[arg(long, conflicts_with_all = ["m2", "m3", "m4", "m5", "m6"])]
        m7: bool,
        /// Check dropped frames and stable 120 FPS during native 100,000-row scrolling.
        #[arg(long, conflicts_with_all = ["m2", "m3", "m4", "m5", "m6", "m7"])]
        m7_native: bool,
        /// Measure native 100,000-row scrolling with Apple Instruments Animation Hitches.
        #[arg(long, conflicts_with_all = ["m2", "m3", "m4", "m5", "m6", "m7", "m7_native", "record"])]
        m7_hitches: bool,
        /// Run the three M8 animation workloads without opening a native window.
        #[arg(long, conflicts_with_all = ["m2", "m3", "m4", "m5", "m6", "m7", "m7_native", "m7_hitches", "m9"])]
        m8: bool,
        /// Run the two M9 desktop integration workloads without opening a native window.
        #[arg(long, conflicts_with_all = ["m2", "m3", "m4", "m5", "m6", "m7", "m7_native", "m7_hitches"])]
        m9: bool,
        /// Measure continuous-layer core and GPU frames without a native window.
        #[arg(long, conflicts_with_all = ["m2", "m3", "m4", "m5", "m6", "m7", "m7_native", "m7_hitches", "m8", "m9"])]
        m10: bool,
        /// Measure input-to-pixel latency in a native window and fullscreen on the same display.
        #[arg(long, conflicts_with_all = ["m2", "m3", "m4", "m5", "m6", "m7", "m7_native", "m7_hitches", "m8", "m9", "m10"])]
        m10_fullscreen: bool,
        /// Run the five M11 developer tools workloads without opening a native window.
        #[arg(long, conflicts_with_all = ["m2", "m3", "m4", "m5", "m6", "m7", "m7_native", "m7_hitches", "m8", "m9", "m10", "m10_fullscreen"])]
        m11: bool,
        /// Record the selected scope in the repository baseline. Run only after human confirmation.
        #[arg(long)]
        record: bool,
    },
    /// Refresh the bilingual README excerpts and complete performance history.
    PerfReport {
        /// Verify generated Markdown without updating files.
        #[arg(long, conflicts_with_all = ["add", "start"])]
        check: bool,
        /// Archive a directory containing run.json and completed measurement artifacts.
        #[arg(long, value_name = "RUN_DIRECTORY")]
        add: Option<std::path::PathBuf>,
        /// Capture the current Git HEAD and working-tree state before measuring.
        #[arg(
            long,
            value_name = "RUN_DIRECTORY",
            conflicts_with = "add",
            requires = "machine"
        )]
        start: Option<std::path::PathBuf>,
        /// Hardware, software and display configuration used for this run.
        #[arg(long, requires = "start")]
        machine: Option<String>,
    },
    /// Create a crate registered in layers.toml without overwriting existing directories.
    NewCrate {
        /// Crate name.
        name: String,
        /// Must exactly match the context in the rules.
        #[arg(long)]
        context: String,
    },
    /// Check the toolchain and external tools without installing them.
    Doctor,
    /// Explicitly install the optional pre-push verification hook.
    InstallHooks {
        /// Back up a different existing hook before replacing it; refuse if a backup already exists.
        #[arg(long, conflicts_with = "uninstall")]
        force: bool,
        /// Remove only a hook whose content exactly matches this command's generated script.
        #[arg(long)]
        uninstall: bool,
    },
}

fn cargo_check(name: &'static str, args: Vec<&'static str>) -> CommandCheck {
    CommandCheck {
        name,
        program: check::cargo_program().to_string_lossy().into_owned(),
        args,
        environment: false,
        required_rust: false,
        remedy: "Check that the Rust toolchain and rustfmt/clippy components are available.",
    }
}

fn doctor(root: &Path, report: &mut Report) {
    let rustc = CommandCheck {
        name: "doctor-rustc",
        program: "rustc".into(),
        args: vec!["--version"],
        environment: true,
        required_rust: true,
        remedy: "Rust stable 1.100.1 is required; install with: rustup toolchain install 1.100.1 --component rustfmt --component clippy",
    };
    let deny = CommandCheck {
        environment: true,
        remedy: "cargo-deny is required; install with: cargo install cargo-deny --locked",
        ..cargo_check("doctor-cargo-deny", vec!["deny", "--version"])
    };
    for check in [&rustc, &deny] {
        report.checks.push(execute(check, root));
    }
    report.checks.push(execute(&targets::DoctorTargets, root));
}

fn run(task: Task, root: &Path, report: &mut Report) {
    if let Task::Web(check) = task {
        report.checks.push(execute(&check, root));
        return;
    }
    if let Task::PerfReport {
        check,
        add,
        start,
        machine,
    } = task
    {
        report.checks.push(execute(
            &perf_report::PerfReport {
                check,
                add,
                start,
                machine,
            },
            root,
        ));
        return;
    }
    if let Task::InstallHooks { force, uninstall } = task {
        report
            .checks
            .push(execute(&hooks::InstallHooks { force, uninstall }, root));
        return;
    }
    if let Task::NewCrate { name, context } = task {
        report
            .checks
            .push(execute(&scaffold::NewCrate { name, context }, root));
        return;
    }
    if let Task::Bench {
        m2,
        m3,
        m4,
        m5,
        m6,
        m7,
        m7_native,
        m7_hitches,
        m8,
        m9,
        m10,
        m10_fullscreen,
        m11,
        record,
    } = task
    {
        if m7_hitches {
            report
                .checks
                .push(execute(&bench::apple::AppleHitchCheck, root));
            return;
        }
        let scope = if m2 {
            bench::Scope::M2
        } else if m3 {
            bench::Scope::M3
        } else if m4 {
            bench::Scope::M4
        } else if m5 {
            bench::Scope::M5
        } else if m6 {
            bench::Scope::M6
        } else if m7 {
            bench::Scope::M7
        } else if m7_native {
            bench::Scope::M7Native
        } else if m8 {
            bench::Scope::M8
        } else if m9 {
            bench::Scope::M9
        } else if m10 {
            bench::Scope::M10
        } else if m10_fullscreen {
            bench::Scope::M10Fullscreen
        } else if m11 {
            bench::Scope::M11
        } else {
            bench::Scope::Full
        };
        report
            .checks
            .push(execute(&bench::BenchCheck { scope, record }, root));
        return;
    }
    if let Task::Snapshot { accept, .. } = task {
        report
            .checks
            .push(execute(&snapshot::SnapshotCheck { accept }, root));
        return;
    }
    run_checks(task, root, report);
}

fn run_checks(task: Task, root: &Path, report: &mut Report) {
    let full = matches!(task, Task::Verify { full: true });
    if matches!(task, Task::Doctor | Task::Targets | Task::Verify { .. }) {
        doctor(root, report);
        if matches!(task, Task::Doctor) || report.exit_code() != 0 {
            return;
        }
    }
    let lint = || {
        cargo_check(
            "lint",
            vec![
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        )
    };
    let format_check = fmt::FmtCheck {
        check: matches!(task, Task::Fmt { check: true } | Task::Verify { .. }),
    };
    let lint_check = lint();
    let include_deps = matches!(task, Task::Deps | Task::Verify { .. });
    let checks: &[&dyn Check] = match task {
        Task::Fmt { .. } => &[&format_check],
        Task::Lint => &[&lint_check],
        Task::Style { packages } => {
            report
                .checks
                .push(execute(&style::StyleCheck { packages }, root));
            return;
        }
        Task::Targets => &[&targets::TargetsCheck],
        Task::Test => &[&test_runner::TestCheck],
        Task::Verify { .. } => &[
            &format_check,
            &style::StyleCheck {
                packages: Vec::new(),
            },
            &lint_check,
            &targets::TargetsCheck,
            &test_runner::TestCheck,
        ],
        Task::Doctor
        | Task::Web(_)
        | Task::Deps
        | Task::Snapshot { .. }
        | Task::Bench { .. }
        | Task::PerfReport { .. }
        | Task::InstallHooks { .. }
        | Task::NewCrate { .. } => &[],
    };
    for &check in checks {
        report.checks.push(execute(check, root));
    }
    if include_deps {
        report.checks.push(execute(&deps::DepsCheck, root));
    }
    if matches!(task, Task::Verify { .. }) {
        report.checks.push(execute(&docs::DocsCheck, root));
    }
    if full {
        report.checks.push(execute(
            &bench::BenchCheck {
                scope: bench::Scope::Full,
                record: false,
            },
            root,
        ));
    }
}

#[expect(
    clippy::print_stderr,
    clippy::print_stdout,
    reason = "this command reports its results and errors to the terminal"
)]
#[expect(
    clippy::expect_used,
    reason = "repository and report serialization invariants must hold for this command"
)]
fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask is under the repository root");
    let mut report = Report::default();
    let mut json = std::env::args_os().any(|arg| arg == "--json");
    if let Err(error) = std::fs::create_dir_all(root.join("target/xtask")) {
        report
            .checks
            .push(CheckResult::error("xtask", error.to_string()));
    } else {
        match Cli::try_parse() {
            Ok(cli) => {
                json = cli.json;
                run(cli.command, root, &mut report);
            }
            Err(error) => {
                if error.exit_code() == 0 {
                    eprintln!("{error}");
                } else {
                    report
                        .checks
                        .push(CheckResult::error("cli", error.to_string()));
                }
            }
        }
    }
    if let Some(file) = report.checks.iter().find_map(|item| {
        if item.name == bench::apple::NAME {
            Some(bench::apple::RESULTS)
        } else {
            bench::Scope::from_check_name(&item.name).map(bench::Scope::results_file)
        }
    }) {
        report.performance = std::fs::read(root.join("target/xtask").join(file))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    }
    let serialized =
        serde_json::to_string_pretty(&report).expect("report contains only serializable values");
    if let Err(error) = std::fs::write(root.join("target/xtask/report.json"), &serialized) {
        report.checks.push(CheckResult::error(
            "report",
            format!("Cannot write report: {error}"),
        ));
    }
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report)
                .expect("report contains only serializable values")
        );
    } else {
        for item in &report.checks {
            println!("{}: {:?} ({} ms)", item.name, item.status, item.duration_ms);
            if (bench::Scope::from_check_name(&item.name).is_some()
                || item.name == bench::apple::NAME
                || matches!(
                    item.name.as_str(),
                    "snapshot" | "new-crate" | "install-hooks"
                ))
                && item.status == report::Status::Pass
                && let Ok(log) =
                    std::fs::read_to_string(root.join(format!("target/xtask/{}.log", item.name)))
            {
                print!("{log}");
            }
            if let Some(summary) = &item.failure_summary {
                eprintln!("{summary}");
            }
        }
        println!(
            "Summary: {} checks, exit code {}; report: target/xtask/report.json",
            report.checks.len(),
            report.exit_code()
        );
    }
    ExitCode::from(report.exit_code())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::error::ErrorKind;

    #[test]
    fn web_app_selection_is_limited_to_build() {
        use web::{Web, WebApp};
        let parse = |args: &[&str]| {
            Cli::try_parse_from(["xtask", "web"].into_iter().chain(args.iter().copied()))
        };
        assert!(matches!(
            parse(&["build", "--release"]).unwrap().command,
            Task::Web(Web::Build {
                release: true,
                app: WebApp::WidgetGallery
            })
        ));
        assert!(matches!(
            parse(&["build", "--release", "--app", "luminous-precision"])
                .unwrap()
                .command,
            Task::Web(Web::Build {
                release: true,
                app: WebApp::LuminousPrecision
            })
        ));
        assert!(parse(&["build", "--app", "unregistered"]).is_err());
        assert!(parse(&["verify", "--app", "luminous-precision"]).is_err());
        assert!(parse(&["smoke", "--release", "--app", "luminous-precision"]).is_err());
    }

    #[test]
    fn targets_subcommand_accepts_global_json() {
        for args in [
            ["xtask", "--json", "targets"],
            ["xtask", "targets", "--json"],
        ] {
            let cli = Cli::try_parse_from(args).expect("valid targets command");
            assert!(matches!(cli.command, Task::Targets));
            assert!(cli.json);
        }
        let error = Cli::try_parse_from(["xtask", "targets", "--target", "other"])
            .err()
            .expect("unexpected target override");
        assert_eq!(error.kind(), ErrorKind::UnknownArgument);
    }

    #[test]
    fn bench_accepts_each_flag_once_in_either_order() {
        for scope in [
            None,
            Some("--m2"),
            Some("--m3"),
            Some("--m4"),
            Some("--m5"),
            Some("--m6"),
            Some("--m7"),
            Some("--m7-native"),
            Some("--m8"),
            Some("--m9"),
            Some("--m10"),
            Some("--m10-fullscreen"),
            Some("--m11"),
        ] {
            for flags in [
                [scope, None],
                [scope, Some("--record")],
                [Some("--record"), scope],
            ] {
                let args = ["xtask", "bench"]
                    .into_iter()
                    .chain(flags.into_iter().flatten());
                let cli = Cli::try_parse_from(args).expect("valid bench flags");
                assert!(matches!(
                    cli.command,
                    Task::Bench { m2, m3, m4, m5, m6, m7, m7_native, m7_hitches, m8, m9, m10, m10_fullscreen, m11, record }
                        if m2 == (scope == Some("--m2"))
                           && m3 == (scope == Some("--m3"))
                           && m4 == (scope == Some("--m4"))
                           && m5 == (scope == Some("--m5"))
                           && m6 == (scope == Some("--m6"))
                           && m7 == (scope == Some("--m7"))
                           && m7_native == (scope == Some("--m7-native"))
                           && !m7_hitches
                           && m8 == (scope == Some("--m8"))
                           && m9 == (scope == Some("--m9"))
                           && m10 == (scope == Some("--m10"))
                           && m10_fullscreen == (scope == Some("--m10-fullscreen"))
                           && m11 == (scope == Some("--m11"))
                           && record == flags.contains(&Some("--record"))
                ));
            }
        }
    }

    #[test]
    fn bench_rejects_invalid_or_conflicting_flags() {
        for (flags, kind) in [
            (&["--m2", "--m2"][..], ErrorKind::ArgumentConflict),
            (&["--record", "--record"][..], ErrorKind::ArgumentConflict),
            (&["--m3", "--m3"][..], ErrorKind::ArgumentConflict),
            (&["--m2", "--m3"][..], ErrorKind::ArgumentConflict),
            (&["--m3", "--m2"][..], ErrorKind::ArgumentConflict),
            (&["--m4", "--m4"][..], ErrorKind::ArgumentConflict),
            (&["--m4", "--m2"][..], ErrorKind::ArgumentConflict),
            (&["--m3", "--m4"][..], ErrorKind::ArgumentConflict),
            (&["--m5", "--m5"][..], ErrorKind::ArgumentConflict),
            (&["--m5", "--m4"][..], ErrorKind::ArgumentConflict),
            (&["--m6", "--m5"][..], ErrorKind::ArgumentConflict),
            (&["--m6", "--m6"][..], ErrorKind::ArgumentConflict),
            (&["--m7", "--m6"][..], ErrorKind::ArgumentConflict),
            (&["--m7", "--m7"][..], ErrorKind::ArgumentConflict),
            (&["--m7-native", "--m4"][..], ErrorKind::ArgumentConflict),
            (&["--m7", "--m7-native"][..], ErrorKind::ArgumentConflict),
            (
                &["--m7-hitches", "--m7-native"][..],
                ErrorKind::ArgumentConflict,
            ),
            (
                &["--record", "--m7-hitches"][..],
                ErrorKind::ArgumentConflict,
            ),
            (
                &["--m7-native", "--m7-native"][..],
                ErrorKind::ArgumentConflict,
            ),
            (&["--m8", "--m8"][..], ErrorKind::ArgumentConflict),
            (&["--m10", "--m10"][..], ErrorKind::ArgumentConflict),
            (&["--m11", "--m11"][..], ErrorKind::ArgumentConflict),
            (&["--m9", "--m9"][..], ErrorKind::ArgumentConflict),
            (&["--m2=true"][..], ErrorKind::TooManyValues),
            (&["layout"][..], ErrorKind::UnknownArgument),
        ] {
            let args = ["xtask", "bench"].into_iter().chain(flags.iter().copied());
            let error = Cli::try_parse_from(args)
                .err()
                .expect("invalid bench flags");
            assert_eq!(error.kind(), kind);
        }
        let scopes = [
            "--m2",
            "--m3",
            "--m4",
            "--m5",
            "--m6",
            "--m7",
            "--m7-native",
            "--m7-hitches",
            "--m8",
            "--m9",
            "--m10",
            "--m10-fullscreen",
            "--m11",
        ];
        for first in scopes {
            for second in scopes {
                let error = Cli::try_parse_from(["xtask", "bench", first, second])
                    .err()
                    .expect("conflicting benchmark scopes");
                assert_eq!(error.kind(), ErrorKind::ArgumentConflict);
            }
        }
        let apple = Cli::try_parse_from(["xtask", "bench", "--m7-hitches"]).expect("Apple scope");
        assert!(matches!(
            apple.command,
            Task::Bench {
                m7_hitches: true,
                ..
            }
        ));
    }
}
