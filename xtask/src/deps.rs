//! Data-driven dependency-direction checks and cargo-deny review.

use std::{collections::BTreeMap, fs, path::Path, process::Command};

use serde::Deserialize;

use crate::{check::Check, report::Status};

#[path = "patches.rs"]
mod patches;
mod roles;

use patches::{PatchRule, patch_violations, validate_patch_rules};

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Rules {
    exempt: Vec<String>,
    forbidden: Vec<String>,
    dev_only: Vec<String>,
    pub(crate) cross_targets: Vec<String>,
    pub(crate) crates: BTreeMap<String, Layer>,
    external: Vec<ExternalRule>,
    #[serde(default)]
    pub(crate) patches: Vec<PatchRule>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Layer {
    pub(crate) context: String,
    pub(crate) role: String,
    #[serde(default)]
    pub(crate) host_only: bool,
    #[serde(default)]
    pub(crate) pure_domain: bool,
    allow: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExternalRule {
    packages: Vec<String>,
    #[serde(default)]
    except: Vec<String>,
    allow: Vec<String>,
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    workspace_members: Vec<String>,
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    dependencies: Vec<Dependency>,
}

#[derive(Deserialize)]
struct Dependency {
    // Cargo returns real package names so renames cannot bypass rules.
    name: String,
    kind: Option<String>,
    target: Option<String>,
}

fn cargo(root: &Path, args: &[&str]) -> std::io::Result<std::process::Output> {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(args)
        .current_dir(root)
        .env("CARGO_TERM_COLOR", "never")
        .output()
}

fn metadata(root: &Path) -> Result<Metadata, String> {
    // No transitive resolution is needed: check all direct declarations, including disabled features and other targets.
    let output = cargo(root, &["metadata", "--format-version", "1", "--no-deps"])
        .map_err(|error| format!("Cannot run cargo metadata: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("Invalid metadata JSON: {error}"))
}

pub(crate) fn read_rules(root: &Path) -> Result<Rules, String> {
    let source = fs::read_to_string(root.join("xtask/layers.toml"))
        .map_err(|error| format!("Cannot read layers.toml: {error}"))?;
    let rules: Rules =
        toml::from_str(&source).map_err(|error| format!("Invalid layers.toml: {error}"))?;
    if rules.cross_targets.is_empty()
        || rules
            .cross_targets
            .iter()
            .any(|target| target.trim().is_empty())
    {
        return Err(
            "layers.toml: cross-targets must contain at least one triple and no blank entries"
                .into(),
        );
    }
    for (name, layer) in &rules.crates {
        if layer.context.is_empty() {
            return Err(format!("layers.toml: {name} is missing context"));
        }
        for dependency in &layer.allow {
            if !rules.crates.contains_key(dependency) {
                return Err(format!(
                    "layers.toml: {name}.allow references unregistered {dependency}"
                ));
            }
        }
    }
    roles::validate(&rules.crates)?;
    validate_patch_rules(&rules.patches)?;
    Ok(rules)
}

fn matches_package(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => pattern == name,
    }
}

fn violations(metadata: &Metadata, rules: &Rules) -> Vec<String> {
    let members: Vec<_> = metadata
        .packages
        .iter()
        .filter(|package| metadata.workspace_members.contains(&package.id))
        .collect();
    let mut errors = Vec::new();
    for package in &members {
        let exempt = rules.exempt.contains(&package.name);
        let layer = rules.crates.get(&package.name);
        if layer.is_none() && !exempt {
            errors.push(format!(
                "{}: violates mandatory registration; not registered in layers.toml",
                package.name
            ));
        }
        for dependency in &package.dependencies {
            let kind = dependency.kind.as_deref().unwrap_or("normal");
            let edge = format!(
                "{} -> {} ({kind}, target {})",
                package.name,
                dependency.name,
                dependency.target.as_deref().unwrap_or("all")
            );
            // The ban on engineering-tool dependencies applies even to exempt members.
            if rules.forbidden.contains(&dependency.name) {
                errors.push(format!("{edge}: violates the forbidden rule"));
                continue;
            }
            if exempt {
                continue;
            }
            if rules.dev_only.contains(&dependency.name) {
                if kind != "dev" {
                    errors.push(format!(
                        "{edge}: violates the dev-only rule; only dev-dependencies are allowed"
                    ));
                }
                continue;
            }
            if members.iter().any(|member| member.name == dependency.name)
                && !layer.is_some_and(|layer| layer.allow.contains(&dependency.name))
            {
                errors.push(format!(
                    "{edge}: violates the crates.{}.allow dependency-direction rule",
                    package.name
                ));
            }
            for rule in &rules.external {
                if rule
                    .packages
                    .iter()
                    .any(|pattern| matches_package(pattern, &dependency.name))
                    && !rule.except.contains(&dependency.name)
                    && !rule.allow.contains(&package.name)
                {
                    errors.push(format!(
                        "{edge}: violates external rule {:?}; only {:?} allowed",
                        rule.packages, rule.allow
                    ));
                }
            }
        }
    }
    errors.sort();
    errors
}

fn deny_status(success: bool, fetched: bool, code: Option<i32>) -> Status {
    if success {
        Status::Pass
    } else if !fetched || code.is_none() {
        Status::Error
    } else {
        Status::Fail
    }
}

fn audit(root: &Path) -> (Status, String) {
    // Explicitly refresh the database first to distinguish network/cache permission errors from advisory findings.
    // Then check the same database offline so a second download failure is not mistaken for a violation.
    let mut log = String::new();
    for (args, fetched) in [
        (vec!["deny", "fetch", "db"], false),
        (vec!["deny", "--offline", "check"], true),
    ] {
        log.push_str(&format!("cargo {}\n", args.join(" ")));
        let output = match cargo(root, &args) {
            Ok(output) => output,
            Err(error) => {
                return (
                    Status::Error,
                    format!("{log}Cannot execute cargo-deny: {error}; run cargo xtask doctor."),
                );
            }
        };
        log.push_str(&String::from_utf8_lossy(&output.stdout));
        log.push_str(&String::from_utf8_lossy(&output.stderr));
        let status = deny_status(output.status.success(), fetched, output.status.code());
        if status != Status::Pass {
            if !fetched {
                log.push_str("\nCannot fetch the advisory database: check networking, proxies, and cache permissions, then retry; security review was not skipped.\n");
            }
            return (status, log);
        }
    }
    (Status::Pass, log)
}

pub(crate) struct DepsCheck;

fn rule_result(result: Result<Vec<String>, String>, success: &str) -> (Status, String) {
    match result {
        Ok(errors) if errors.is_empty() => (Status::Pass, format!("{success}\n")),
        Ok(errors) => (Status::Fail, format!("{}\n", errors.join("\n"))),
        Err(error) => (Status::Error, format!("{error}\n")),
    }
}

impl Check for DepsCheck {
    fn name(&self) -> &str {
        "deps"
    }

    fn run(&self, root: &Path) -> (Status, String) {
        let (status, mut log) = match read_rules(root) {
            Ok(rules) => {
                let (patch_status, mut log) = rule_result(
                    patch_violations(root, &rules),
                    "Upstream patch checks passed.",
                );
                let (direction_status, direction_log) = rule_result(
                    metadata(root).map(|data| violations(&data, &rules)),
                    "Dependency-direction checks passed.",
                );
                log.push_str(&direction_log);
                (combined_status(patch_status, direction_status), log)
            }
            Err(error) => (Status::Error, format!("{error}\n")),
        };
        // Continue the audit to retain advisory and license diagnostics.
        let (audit_status, audit_log) = audit(root);
        log.push_str(&audit_log);
        (combined_status(status, audit_status), log)
    }
}

fn combined_status(first: Status, second: Status) -> Status {
    match (first, second) {
        (Status::Error, _) | (_, Status::Error) => Status::Error,
        (Status::Fail, _) | (_, Status::Fail) => Status::Fail,
        _ => Status::Pass,
    }
}

#[cfg(test)]
#[path = "deps_tests.rs"]
mod tests;
