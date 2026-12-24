//! Cargo is invoked with fixed arguments, in separate builds for the application
//! and installer. Its JSON output identifies artifacts even with a custom target dir.

use crate::{Build, Error, Format, invalid, keys::Signing};
use oxiview_installer_core::Trust;
use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

fn cargo() -> Command {
    Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

fn compile(command: &mut Command, name: &str) -> Result<PathBuf, Error> {
    use std::process::Stdio;
    let output = command
        .args(["--message-format=json-render-diagnostics", "--bin", name])
        .stderr(Stdio::inherit())
        .output()?;
    if !output.status.success() {
        return Err(invalid(format!(
            "could not build {name}: {}",
            output.status
        )));
    }
    let artifact = output
        .stdout
        .split(|b| *b == b'\n')
        .filter_map(|s| serde_json::from_slice::<serde_json::Value>(s).ok())
        .find_map(|v| {
            (v["reason"] == "compiler-artifact" && v["target"]["name"] == name)
                .then(|| v["executable"].as_str().map(PathBuf::from))
                .flatten()
        });
    artifact.ok_or_else(|| invalid(format!("Cargo returned no executable for {name}")))
}

pub(super) fn prepare(build: &mut Build, binary: &str) -> Result<(), Error> {
    if !build.release {
        return Ok(());
    }
    let setup = build.format.contains(&Format::Setup);
    let templates = setup && build.stub.is_none() && build.maintenance.is_none();
    let trust = if setup {
        Some(Signing::load(build.signing_key.as_deref(), build.dev_unsigned)?.trust())
    } else {
        None
    };
    if build.binary.is_none() {
        let mut cmd = cargo();
        cmd.args(["build", "--release", "--target", &build.target]);
        if let Some(path) = &build.manifest_path {
            cmd.arg("--manifest-path").arg(path);
        }
        build.binary = Some(compile(&mut cmd, binary)?);
    }
    if templates && let Some(trust) = trust {
        build.stub = Some(template(build, "oxiview-setup", "oxiview-setup", trust)?);
        build.maintenance = Some(template(
            build,
            "oxiview-windows-installer",
            "oxiview-maintenance",
            trust,
        )?);
    }
    Ok(())
}

fn template(build: &Build, package: &str, binary: &str, trust: Trust) -> Result<PathBuf, Error> {
    let mut cmd = cargo();
    cmd.args([
        "build",
        "--profile",
        "installer",
        "--target",
        &build.target,
        "-p",
        package,
    ])
    .env_remove("CARGO_ENCODED_RUSTFLAGS")
    .env("RUSTFLAGS", "-Ctarget-feature=+crt-static")
    .env_remove("OXIVIEW_INSTALLER_PUBLIC_KEY");
    if let Some(path) = &build.tools_manifest {
        cmd.arg("--manifest-path").arg(path);
    }
    match trust {
        Trust::Development => {
            cmd.args(["--features", "dev-unsigned"]);
        }
        Trust::Signed(_) => {
            cmd.env("OXIVIEW_INSTALLER_PUBLIC_KEY", trust.marker());
        }
    }
    compile(&mut cmd, binary)
}

pub(super) fn preview(
    scenario: &str,
    locale: Option<&str>,
    headless: bool,
    stub: Option<&Path>,
) -> Result<(), Error> {
    let mut cmd = if let Some(path) = stub {
        Command::new(path.canonicalize()?)
    } else {
        let mut cmd = cargo();
        cmd.args(["run", "-p", "oxiview-setup", "--"]);
        cmd
    };
    if headless {
        cmd.arg("--headless");
    } else {
        cmd.args(["--preview", scenario]);
        if let Some(locale) = locale {
            cmd.args(["--locale", locale]);
        }
    }
    let status = cmd.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(invalid(format!("installer exited with {status}")))
    }
}
