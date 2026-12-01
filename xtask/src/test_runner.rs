//! Compile workspace tests once and run Cargo's test artifacts in a bounded worker pool.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet, VecDeque},
    ffi::OsStr,
    fmt::Write,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;

use crate::{
    check::{Check, cargo_command, cargo_program},
    report::Status,
};

const LOG_DETAILS: &str = "\n--- Full test log ---\n";

pub(crate) struct TestCheck;

impl Check for TestCheck {
    fn name(&self) -> &str {
        "test"
    }

    fn run(&self, root: &Path) -> (Status, String) {
        let mut log = String::new();
        let messages = match compile(root, &mut log) {
            Ok(messages) => messages,
            Err(status) => return (status, log),
        };
        let metadata = match read_metadata(root, &mut log) {
            Ok(metadata) => metadata,
            Err(error) => return (Status::Error, format!("{error}\n{log}")),
        };
        let packages = workspace_packages(&metadata);
        let binaries = match parse_artifacts(&messages, &packages) {
            Ok(binaries) if !binaries.is_empty() => binaries,
            Ok(_) => {
                return (
                    Status::Error,
                    format!("Cargo reported no workspace test executables\n{log}"),
                );
            }
            Err(error) => return (Status::Error, format!("{error}\n{log}")),
        };

        let cores = thread::available_parallelism().ok().map(|n| n.get());
        let workers = cores.map_or(4, |n| (n / 2).clamp(2, 6));
        let test_threads = cores.map_or(2, |n| (n / 2).clamp(2, 6));
        let _ = writeln!(
            log,
            "Scheduling up to {workers} binaries with {test_threads} harness threads each"
        );
        let (serial, parallel): (Vec<_>, Vec<_>) = binaries
            .iter()
            .partition(|binary| binary.target == "production_boundary");
        let cargo = cargo_program();
        let mut results: Vec<_> = serial
            .into_iter()
            .map(|binary| binary.run(&cargo, test_threads))
            .collect();
        results.extend(run_parallel(parallel, &cargo, workers, test_threads));

        let (doc_crates, doctests) = match doctest_crates(&packages) {
            Ok(crates) if !crates.is_empty() => {
                let result = run_doctests(root, &crates);
                (crates, Some(result))
            }
            Ok(crates) => (crates, None),
            Err(error) => (
                BTreeSet::new(),
                Some(RunResult {
                    label: "Doc-test discovery".into(),
                    status: Status::Error,
                    elapsed: Duration::ZERO,
                    output: error,
                }),
            ),
        };
        finish(log, &results, &doc_crates, doctests.as_ref())
    }

    fn failure_summary<'a>(&self, log: &'a str) -> &'a str {
        log.split_once(LOG_DETAILS)
            .map_or(log, |(summary, _)| summary)
    }
}

fn compile(root: &Path, log: &mut String) -> Result<Vec<Value>, Status> {
    if let Err(error) = fs::create_dir_all(root.join("target/tmp")) {
        let _ = writeln!(log, "Cannot create target/tmp: {error}");
        return Err(Status::Error);
    }
    let args = ["test", "--workspace", "--no-run", "--message-format=json"];
    let _ = writeln!(log, "$ cargo {}", args.join(" "));
    let output = cargo_command(root).args(args).output().map_err(|error| {
        let _ = writeln!(log, "Cannot compile workspace tests: {error}");
        Status::Error
    })?;
    log.push_str(&String::from_utf8_lossy(&output.stderr));
    let mut messages = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        match serde_json::from_str::<Value>(line) {
            Ok(message) if message["reason"] == "compiler-artifact" => messages.push(message),
            Ok(message) if message["reason"] == "compiler-message" => {
                if let Some(rendered) = message["message"]["rendered"].as_str() {
                    log.push_str(rendered);
                }
            }
            Ok(_) => {}
            Err(_) => {
                let _ = writeln!(log, "{line}");
            }
        }
    }
    if !output.status.success() {
        let _ = writeln!(log, "Workspace test compilation failed: {}", output.status);
        return Err(Status::Fail);
    }
    Ok(messages)
}

fn read_metadata(root: &Path, log: &mut String) -> Result<Value, String> {
    let args = ["metadata", "--format-version", "1", "--no-deps"];
    let _ = writeln!(log, "\n$ cargo {}", args.join(" "));
    let output = cargo_command(root)
        .args(args)
        .output()
        .map_err(|error| format!("Cannot run cargo metadata: {error}"))?;
    log.push_str(&String::from_utf8_lossy(&output.stderr));
    if !output.status.success() {
        return Err(format!("cargo metadata failed: {}", output.status));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("Invalid cargo metadata JSON: {error}"))
}

fn workspace_packages(metadata: &Value) -> BTreeMap<&str, &Value> {
    let members = metadata["workspace_members"]
        .as_array()
        .into_iter()
        .flatten();
    let members: HashSet<_> = members.filter_map(Value::as_str).collect();
    metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|package| Some((package["id"].as_str()?, package)))
        .filter(|(id, _)| members.contains(id))
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
struct TestBinary {
    package: String,
    directory: PathBuf,
    target: String,
    kind: Vec<String>,
    executable: PathBuf,
}

fn parse_artifacts(
    messages: &[Value],
    packages: &BTreeMap<&str, &Value>,
) -> Result<Vec<TestBinary>, String> {
    let mut binaries = Vec::new();
    let mut seen = HashSet::new();
    for message in messages {
        if message["reason"] != "compiler-artifact" || message["profile"]["test"] != true {
            continue;
        }
        let Some(executable) = message["executable"].as_str() else {
            continue;
        };
        if !seen.insert(executable) {
            continue;
        }
        let target = &message["target"];
        let package = message["package_id"]
            .as_str()
            .and_then(|id| packages.get(id));
        let fields = (
            package.and_then(|package| package["name"].as_str()),
            message["manifest_path"]
                .as_str()
                .and_then(|path| Path::new(path).parent()),
            target["name"].as_str(),
            target["kind"].as_array(),
        );
        let (Some(package), Some(directory), Some(target), Some(kind)) = fields else {
            return Err(format!("Incomplete Cargo test artifact for {executable}"));
        };
        let kind = kind
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        binaries.push(TestBinary {
            package: package.into(),
            directory: directory.into(),
            target: target.into(),
            kind,
            executable: executable.into(),
        });
    }
    Ok(binaries)
}

impl TestBinary {
    fn uses_gpu(&self) -> bool {
        self.package == "oxiview-render-wgpu"
            || self.target.contains("gpu")
            || self.target.contains("m1_")
            || matches!(
                (self.package.as_str(), self.target.as_str()),
                (
                    "oxiview-app",
                    "m4_hybrid_glyphs" | "m4_paths" | "m4_text_decorations" | "renderers"
                ) | ("snake", "rendering")
            )
    }

    fn priority(&self) -> u8 {
        if self.package == "oxiview-lsp" && self.target == "protocol" {
            0
        } else if self.uses_gpu()
            || matches!(
                self.target.as_str(),
                "settings"
                    | "parity"
                    | "process"
                    | "rendering"
                    | "headless_cli"
                    | "widget_gallery"
                    | "widget-gallery"
                    | "motion_lab"
                    | "motion-lab"
                    | "compile_oxi"
                    | "log_viewer_oxi"
                    | "log-viewer-oxi"
                    | "release_replay"
            )
        {
            1
        } else if self
            .kind
            .iter()
            .any(|kind| matches!(kind.as_str(), "test" | "example"))
        {
            2
        } else {
            3
        }
    }

    fn run(&self, cargo: &OsStr, test_threads: usize) -> RunResult {
        run_command(
            format!(
                "{} / {} ({})",
                self.package,
                self.target,
                self.kind.join(", ")
            ),
            Command::new(&self.executable)
                .arg("--test-threads")
                .arg(test_threads.to_string())
                .current_dir(&self.directory)
                .env("CARGO", cargo)
                .env_remove("RUST_TEST_NOCAPTURE"),
        )
    }
}

#[expect(
    clippy::expect_used,
    reason = "a poisoned queue or crashed worker invalidates the test run"
)]
fn run_parallel(
    mut binaries: Vec<&TestBinary>,
    cargo: &OsStr,
    workers: usize,
    test_threads: usize,
) -> Vec<RunResult> {
    binaries.sort_by(|left, right| {
        (
            left.priority(),
            &left.package,
            &left.target,
            &left.executable,
        )
            .cmp(&(
                right.priority(),
                &right.package,
                &right.target,
                &right.executable,
            ))
    });
    let workers = workers.min(binaries.len());
    let pending = Mutex::new(VecDeque::from(binaries));
    let gpu_slot = Mutex::new(());
    let results = thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut results = Vec::new();
                    loop {
                        let (binary, gpu) = {
                            let mut queue = pending.lock().expect("test queue lock");
                            if queue.is_empty() {
                                break;
                            }
                            let gpu = queue
                                .iter()
                                .any(|binary| binary.uses_gpu())
                                .then(|| gpu_slot.try_lock().ok())
                                .flatten();
                            if let Some(index) = queue
                                .iter()
                                .position(|binary| gpu.is_some() || !binary.uses_gpu())
                            {
                                let binary = queue.remove(index).expect("scheduled test binary");
                                let gpu = if binary.uses_gpu() { gpu } else { None };
                                (binary, gpu)
                            } else {
                                // Only GPU binaries remain while another worker owns `gpu_slot`;
                                // release the queue lock before waiting for the GPU slot.
                                drop(queue);
                                let gpu = gpu_slot.lock().expect("gpu slot lock");
                                let mut queue = pending.lock().expect("test queue lock");
                                let Some(binary) = queue.pop_front() else {
                                    break;
                                };
                                (binary, Some(gpu))
                            }
                        };
                        results.push(binary.run(cargo, test_threads));
                        drop(gpu);
                    }
                    results
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().expect("test worker"))
            .collect()
    });
    assert!(
        pending.into_inner().expect("test queue lock").is_empty(),
        "all scheduled test binaries must run"
    );
    results
}

fn doctest_crates(packages: &BTreeMap<&str, &Value>) -> Result<BTreeSet<String>, String> {
    let mut crates = BTreeSet::new();
    for package in packages.values() {
        let targets = package["targets"].as_array().into_iter().flatten();
        let kinds = targets.flat_map(|target| target["kind"].as_array().into_iter().flatten());
        if !kinds
            .filter_map(Value::as_str)
            .any(|kind| matches!(kind, "lib" | "proc-macro"))
        {
            continue;
        }
        let name = package["name"]
            .as_str()
            .ok_or("Missing package name in cargo metadata")?;
        let directory = package["manifest_path"]
            .as_str()
            .and_then(|path| Path::new(path).parent())
            .ok_or_else(|| format!("Missing manifest directory for {name}"))?;
        let source = directory.join("src");
        if source.is_dir()
            && scan_doc_sources(&source)
                .map_err(|error| format!("Cannot inspect doc-test sources for {name}: {error}"))?
        {
            crates.insert(name.into());
        }
    }
    Ok(crates)
}

fn scan_doc_sources(directory: &Path) -> io::Result<bool> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        let contains_docs = if entry.file_type()?.is_dir() {
            scan_doc_sources(&path)?
        } else {
            path.extension() == Some(OsStr::new("rs"))
                && source_has_doctest_marker(&fs::read_to_string(&path)?)
        };
        if contains_docs {
            return Ok(true);
        }
    }
    Ok(false)
}

fn source_has_doctest_marker(source: &str) -> bool {
    source.contains("```") || source.contains("include_str!")
}

fn run_doctests(root: &Path, crates: &BTreeSet<String>) -> RunResult {
    let args: Vec<_> = ["test", "--doc"]
        .into_iter()
        .chain(crates.iter().flat_map(|name| ["-p", name.as_str()]))
        .collect();
    run_command(
        format!("$ cargo {}", args.join(" ")),
        cargo_command(root)
            .args(&args)
            .env_remove("RUST_TEST_NOCAPTURE"),
    )
}

struct RunResult {
    label: String,
    status: Status,
    elapsed: Duration,
    output: String,
}

fn run_command(label: String, command: &mut Command) -> RunResult {
    let start = Instant::now();
    let (status, output) = match command.output() {
        Ok(output) => {
            let mut log = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            let status = if output.status.success() {
                Status::Pass
            } else {
                let _ = writeln!(log, "Process status: {}", output.status);
                Status::Fail
            };
            (status, log)
        }
        Err(error) => (Status::Error, format!("Cannot run {command:?}: {error}\n")),
    };
    RunResult {
        label,
        status,
        elapsed: start.elapsed(),
        output,
    }
}

fn finish(
    mut log: String,
    results: &[RunResult],
    crates: &BTreeSet<String>,
    doctests: Option<&RunResult>,
) -> (Status, String) {
    let mut status = Status::Pass;
    let mut failures = String::new();
    for result in results.iter().chain(doctests) {
        let destination = match result.status {
            Status::Pass => &mut log,
            Status::Fail => {
                if status == Status::Pass {
                    status = Status::Fail;
                }
                &mut failures
            }
            Status::Error => {
                status = Status::Error;
                &mut failures
            }
        };
        let _ = writeln!(
            destination,
            "\n--- {}: {:?} ({} ms) ---\n{}",
            result.label,
            result.status,
            result.elapsed.as_millis(),
            result.output
        );
    }
    let _ = writeln!(
        log,
        "\nTest binaries run: {}\nDoc-test crates checked: {}",
        results.len(),
        crates.len()
    );
    if !crates.is_empty() {
        let _ = writeln!(
            log,
            "{}",
            crates
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    let mut slowest: Vec<_> = results.iter().collect();
    slowest.sort_by(|left, right| {
        right
            .elapsed
            .cmp(&left.elapsed)
            .then_with(|| left.label.cmp(&right.label))
    });
    log.push_str("Slowest test binaries:\n");
    for result in slowest.into_iter().take(10) {
        let _ = writeln!(
            log,
            "  {:>6} ms  {}",
            result.elapsed.as_millis(),
            result.label
        );
    }
    if status != Status::Pass {
        log = format!("Workspace test failures:\n{failures}{LOG_DETAILS}{log}");
    }
    (status, log)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn artifacts_include_each_reported_test_executable_once() {
        let package = json!({"name": "oxiview-app"});
        let packages = BTreeMap::from([("opaque id", &package)]);
        let artifact = json!({
            "reason": "compiler-artifact", "profile": {"test": true},
            "package_id": "opaque id", "manifest_path": "/workspace/crates/app/Cargo.toml",
            "target": {"name": "headless", "kind": ["test"]},
            "executable": "/workspace/target/debug/headless"
        });
        let mut normal_binary = artifact.clone();
        normal_binary["profile"]["test"] = json!(false);
        let mut no_executable = artifact.clone();
        no_executable["executable"] = Value::Null;
        let mut example = artifact.clone();
        example["target"] = json!({"name": "sample", "kind": ["example"]});
        example["executable"] = json!("/workspace/target/debug/example/sample");
        let messages = [
            json!({"reason": "compiler-message"}),
            normal_binary,
            no_executable,
            artifact.clone(),
            artifact,
            example,
        ];
        let binaries = parse_artifacts(&messages, &packages).expect("valid test artifacts");
        assert_eq!(binaries.len(), 2);
        assert_eq!(
            binaries[0],
            TestBinary {
                package: "oxiview-app".into(),
                directory: "/workspace/crates/app".into(),
                target: "headless".into(),
                kind: vec!["test".into()],
                executable: "/workspace/target/debug/headless".into(),
            }
        );
        assert_eq!(binaries[1].kind, ["example"]);
    }

    #[test]
    fn scheduling_prioritizes_heavy_and_integration_tests_and_identifies_gpu_users() {
        let binary = |package: &str, target: &str, kind: &str| TestBinary {
            package: package.into(),
            directory: PathBuf::new(),
            target: target.into(),
            kind: vec![kind.into()],
            executable: PathBuf::new(),
        };
        let protocol = binary("oxiview-lsp", "protocol", "test");
        let heavy = binary("widget-gallery", "widget-gallery", "bin");
        let integration = binary("oxiview-text", "editing", "test");
        let unit = binary("oxiview-base", "oxiview_base", "lib");
        assert!(protocol.priority() < heavy.priority());
        assert!(heavy.priority() < integration.priority());
        assert!(integration.priority() < unit.priority());
        for (package, target) in [
            ("oxiview-render-wgpu", "adapter"),
            ("oxiview-app", "m2_gpu_geometry"),
            ("regressions", "m1_perf"),
            ("oxiview-app", "m4_paths"),
            ("snake", "rendering"),
        ] {
            assert!(binary(package, target, "test").uses_gpu(), "{target}");
        }
        assert!(!integration.uses_gpu());
    }

    #[test]
    fn detects_regular_compile_fail_and_included_doc_sources() {
        for source in [
            "/// ```\n/// assert!(true);\n/// ```",
            "//! ```compile_fail\n//! let _: u32 = ();\n//! ```",
            "#[doc = include_str!(\"../README.md\")]",
            "const ASSET: &str = include_str!(\"fixture.txt\");",
        ] {
            assert!(source_has_doctest_marker(source), "{source}");
        }
        for source in [
            "/// `inline code` only\npub struct Example;",
            "//! Just prose.\nfn example() {}",
            "",
        ] {
            assert!(!source_has_doctest_marker(source), "{source}");
        }
    }
}
