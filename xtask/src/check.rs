//! Common check abstraction and subprocess execution.

use std::{ffi::OsString, path::Path, process::Command, time::Instant};

use crate::report::{CheckResult, Status};

/// Checks implement this interface; the shared executor records timing, logs, and error categories.
pub(crate) trait Check {
    fn name(&self) -> &str;
    fn run(&self, root: &Path) -> (Status, String);
    fn artifacts(&self) -> &[&str] {
        &[]
    }
    fn failure_summary<'a>(&self, log: &'a str) -> &'a str {
        log
    }
}

pub(crate) fn cargo_program() -> OsString {
    std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into())
}

pub(crate) fn cargo_command(root: &Path) -> Command {
    let mut command = Command::new(cargo_program());
    command.current_dir(root).env("CARGO_TERM_COLOR", "never");
    command
}

pub(crate) struct CommandCheck {
    pub name: &'static str,
    pub program: String,
    pub args: Vec<&'static str>,
    pub environment: bool,
    pub required_rust: bool,
    pub remedy: &'static str,
}

impl Check for CommandCheck {
    fn name(&self) -> &str {
        self.name
    }

    fn run(&self, root: &Path) -> (Status, String) {
        let output = Command::new(&self.program)
            .args(&self.args)
            .current_dir(root)
            .env("CARGO_TERM_COLOR", "never")
            .output();
        let output = match output {
            Ok(output) => output,
            Err(error) => {
                return (
                    Status::Error,
                    format!("Cannot execute {}: {error}\n{}", self.program, self.remedy),
                );
            }
        };
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let mut log = format!("{stdout}{stderr}");
        let status = if output.status.success() && (!self.required_rust || supported_rust(&stdout))
        {
            Status::Pass
        } else if self.environment || output.status.code().is_none() {
            log.push_str(&format!("\nEnvironment check failed: {}\n", self.remedy));
            Status::Error
        } else {
            Status::Fail
        };
        if status != Status::Pass {
            log.push_str(&format!("\nProcess status: {}\n", output.status));
        }
        (status, log)
    }
}

fn supported_rust(output: &str) -> bool {
    let mut words = output.split_whitespace();
    words.next() == Some("rustc")
        && words.next().is_some_and(|version| {
            let parts: Vec<_> = version.split('.').collect();
            parts.len() == 3
                && parts[0] == "1"
                && parts[1] == "100"
                && parts[2].parse::<u32>().is_ok_and(|patch| patch >= 1)
        })
}

pub(crate) fn execute(check: &dyn Check, root: &Path) -> CheckResult {
    let start = Instant::now();
    let (mut status, mut log) = check.run(root);
    let mut failure_summary =
        (status != Status::Pass).then(|| check.failure_summary(&log).to_owned());
    if check.name() == "test"
        && let Some(summary) = &mut failure_summary
        && crate::snapshot::has_pending(root)
    {
        let hint = "\nPending pixel snapshots; run cargo xtask snapshot --review.\n";
        summary.push_str(hint);
        log.push_str(hint);
    }
    let path = format!("target/xtask/{}.log", check.name());
    let mut artifacts = Vec::new();
    match std::fs::write(root.join(&path), &log) {
        Ok(()) => artifacts.push(path),
        Err(error) => {
            status = Status::Error;
            failure_summary
                .get_or_insert_with(String::new)
                .push_str(&format!("\nCannot write log: {error}"));
        }
    }
    for artifact in check.artifacts() {
        let path = format!("target/xtask/{artifact}");
        if root.join(&path).is_file() {
            artifacts.push(path);
        }
    }
    CheckResult {
        name: check.name().into(),
        status,
        duration_ms: start.elapsed().as_millis(),
        failure_summary,
        artifacts,
    }
}

#[cfg(test)]
mod tests {
    use super::supported_rust;

    #[test]
    fn accepts_only_required_stable_release() {
        assert!(supported_rust("rustc 1.100.1 (abc 2026-11-27)"));
        for version in [
            "rustc 1.99.0",
            "rustc 1.100.0",
            "rustc 1.1000.1",
            "rustc 1.100.1-nightly",
            "rustc 1.100.1-beta.1",
            "cargo 1.100.1",
            "",
        ] {
            assert!(!supported_rust(version), "{version}");
        }
    }
}
