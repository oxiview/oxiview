//! Enforce semantic color references in the repository's shipped native theme rules.

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
};
use toml::Table;

fn collect_themes(dir: &Path, themes: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            collect_themes(&path, themes)?;
        } else if path.extension().is_some_and(|ext| ext == "toml") {
            themes.push(path);
        }
    }
    Ok(())
}

fn check_rules(rules: &Table, path: &str, failures: &mut Vec<String>) {
    for (name, value) in rules {
        let key = format!("{path}.{name}");
        if let Some(children) = value.as_table() {
            check_rules(children, &key, failures);
        } else if matches!(
            name.as_str(),
            "background" | "border_color" | "text_color" | "color"
        ) && !value.as_str().is_some_and(|color| color.starts_with('@'))
        {
            failures.push(format!("{key} must reference a semantic color role"));
        }
    }
}

#[test]
fn official_native_theme_rules_use_the_house_palette() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("missing workspace")?;
    let mut themes = Vec::new();
    for parent in ["crates", "examples"] {
        for entry in fs::read_dir(root.join(parent))? {
            let package = entry?;
            if !package.file_type()?.is_dir()
                || (parent == "crates"
                    && !package
                        .file_name()
                        .to_string_lossy()
                        .starts_with("oxiview-widgets"))
            {
                continue;
            }
            let path = package.path();
            if path.join("src").is_dir() {
                collect_themes(&path.join("src"), &mut themes)?;
            }
            if path.join("theme.toml").is_file() {
                themes.push(path.join("theme.toml"));
            }
        }
    }
    let mut failures = Vec::new();
    for path in themes {
        let doc = fs::read_to_string(&path)?.parse::<Table>()?;
        if let Some(rules) = doc.get("rules").and_then(toml::Value::as_table) {
            let relative = path.strip_prefix(root)?.display();
            if doc.contains_key("version")
                && doc.get("palette").and_then(toml::Value::as_str) != Some("linear")
            {
                failures.push(format!(
                    "{relative} must declare the Linear Precision palette"
                ));
            }
            check_rules(rules, &format!("{relative}: rules"), &mut failures);
        }
    }
    failures.sort();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

#[test]
fn nested_state_and_focus_colors_are_checked() {
    let rules: Table = r##"[button.hovered]
background = "@container"
focus_ring = { color = "#ffffff", width = 2 }
"##
    .parse()
    .expect("valid theme fragment");
    let mut failures = Vec::new();
    check_rules(&rules, "rules", &mut failures);
    assert_eq!(
        failures,
        ["rules.button.hovered.focus_ring.color must reference a semantic color role"]
    );
}
