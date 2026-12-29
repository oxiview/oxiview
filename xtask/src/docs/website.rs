//! Keep manually written release copy tied to the public version in the changelog.
//! This part of the desktop gate needs neither a website export nor a JS runtime.
use std::{fs, io, path::Path};

const RELEASE: &str = "website/content/release.json";

pub(super) fn check(root: &Path, failures: &mut Vec<String>) -> io::Result<()> {
    // Standalone Markdown fixtures have no workspace or release data.
    if !root.join("Cargo.toml").is_file() && !root.join(RELEASE).is_file() {
        return Ok(());
    }
    for file in ["website/README.md", RELEASE] {
        if !root.join(file).is_file() {
            failures.push(format!("{file}: required website documentation is missing"));
        }
    }
    if !root.join(RELEASE).is_file() {
        return Ok(());
    }
    let changelog = fs::read_to_string(root.join("CHANGELOG.md"))?;
    let Some(version) = changelog.lines().find_map(|line| {
        let (version, _) = line.strip_prefix("## [")?.split_once(']')?;
        version
            .starts_with(|c: char| c.is_ascii_digit())
            .then_some(version)
    }) else {
        failures.push("CHANGELOG.md: missing numbered release for the website".into());
        return Ok(());
    };
    let data = fs::read_to_string(root.join(RELEASE))?;
    let notes = match serde_json::from_str::<serde_json::Value>(&data) {
        Ok(notes) => notes,
        Err(error) => {
            failures.push(format!("{RELEASE}: {error}"));
            return Ok(());
        }
    };
    if notes["version"].as_str() != Some(version) {
        failures.push(format!(
            "{RELEASE}: review the release summary and development-only features for CHANGELOG.md [{version}] before updating the website version"
        ));
    }
    for field in ["summary", "summaryZh", "development", "developmentZh"] {
        if notes[field].as_str().is_none_or(|s| s.trim().is_empty()) {
            failures.push(format!("{RELEASE}: missing {field} for {version}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::tests::Fixture;

    #[test]
    fn numbered_release_requires_reviewed_website_copy() {
        let fixture = Fixture::new();
        let root = &fixture.0;
        fs::write(root.join("Cargo.toml"), "[workspace]").unwrap();
        fs::write(
            root.join("CHANGELOG.md"),
            "## [Unreleased]\n## [1.0.0] - 2026-12-01\n## [0.9.0]\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("website/content")).unwrap();
        fs::write(root.join("website/README.md"), "Website").unwrap();
        let failures = || {
            let mut errors = Vec::new();
            check(root, &mut errors).unwrap();
            errors.join("\n")
        };
        assert!(failures().contains(RELEASE));
        fs::write(root.join(RELEASE), r#"{"version":"0.9.0"}"#).unwrap();
        assert!(failures().contains("CHANGELOG.md [1.0.0]"));
        assert!(failures().contains("summaryZh"));
        fs::write(root.join(RELEASE),r#"{"version":"1.0.0","summary":"s","summaryZh":"s","development":"d","developmentZh":"d"}"#).unwrap();
        assert!(failures().is_empty());
    }
}
