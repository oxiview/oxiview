//! Cross-target toolchain validation and strict Clippy checks.

use std::{fmt::Write, fs, path::Path, process::Command};

use crate::{
    check::{Check, cargo_command},
    deps::read_rules,
    report::Status,
};

pub(crate) struct DoctorTargets;

impl Check for DoctorTargets {
    fn name(&self) -> &str {
        "doctor-targets"
    }

    fn run(&self, root: &Path) -> (Status, String) {
        let rules = match read_rules(root) {
            Ok(rules) => rules,
            Err(error) => return (Status::Error, error),
        };
        let output = match Command::new("rustc")
            .args(["--print", "sysroot"])
            .current_dir(root)
            .output()
        {
            Ok(output) if output.status.success() => output,
            Ok(output) => {
                return (
                    Status::Error,
                    format!(
                        "rustc --print sysroot failed: {}",
                        String::from_utf8_lossy(&output.stderr)
                    ),
                );
            }
            Err(error) => {
                return (
                    Status::Error,
                    format!("Cannot run rustc --print sysroot: {error}"),
                );
            }
        };
        let stdout = String::from_utf8_lossy(&output.stdout);
        let rustlib = Path::new(stdout.trim_end()).join("lib/rustlib");
        let missing: Vec<_> = rules
            .cross_targets
            .iter()
            .filter(|triple| {
                let lib = rustlib.join(triple).join("lib");
                !fs::read_dir(lib).is_ok_and(|entries| {
                    entries.flatten().any(|entry| {
                        entry.file_name().to_str().is_some_and(|name| {
                            name.starts_with("libstd-") && name.ends_with(".rlib")
                        })
                    })
                })
            })
            .map(String::as_str)
            .collect();
        if missing.is_empty() {
            (
                Status::Pass,
                format!(
                    "Installed Rust targets: {}\n",
                    rules.cross_targets.join(", ")
                ),
            )
        } else {
            (
                Status::Error,
                format!(
                    "Missing Rust standard libraries under {}: {}\nInstall missing target toolchains with: rustup target add {}\n",
                    rustlib.display(),
                    missing.join(", "),
                    missing.join(" ")
                ),
            )
        }
    }
}

pub(crate) struct TargetsCheck;

impl Check for TargetsCheck {
    fn name(&self) -> &str {
        "targets"
    }

    fn run(&self, root: &Path) -> (Status, String) {
        let rules = match read_rules(root) {
            Ok(rules) => rules,
            Err(error) => return (Status::Error, error),
        };
        let packages: Vec<_> = rules
            .crates
            .iter()
            .filter(|(name, layer)| {
                !layer.host_only && root.join("crates").join(name).join("Cargo.toml").is_file()
            })
            .flat_map(|(name, _)| ["-p", name.as_str()])
            .collect();
        if packages.is_empty() {
            return (
                Status::Error,
                "No registered framework crates are available for cross-target Clippy".into(),
            );
        }

        let mut status = Status::Pass;
        let mut log = String::new();
        for triple in &rules.cross_targets {
            let mut command = cargo_command(root);
            command
                .args(["clippy", "--target", triple])
                .args(&packages)
                .args(["--", "-D", "warnings"]);
            let _ = writeln!(
                log,
                "$ cargo clippy --target {triple} {} -- -D warnings",
                packages.join(" ")
            );
            match command.output() {
                Ok(output) => {
                    log.push_str(&String::from_utf8_lossy(&output.stdout));
                    log.push_str(&String::from_utf8_lossy(&output.stderr));
                    let _ = writeln!(log, "Process status: {}\n", output.status);
                    if output.status.code().is_none() {
                        status = Status::Error;
                    } else if !output.status.success() && status == Status::Pass {
                        status = Status::Fail;
                    }
                }
                Err(error) => {
                    status = Status::Error;
                    let _ = writeln!(log, "Cannot run cargo clippy for {triple}: {error}\n");
                }
            }
        }
        (status, log)
    }
}
