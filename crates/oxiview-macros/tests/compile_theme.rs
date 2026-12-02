//! Checks theme compilation, Cargo dependency tracking, and both file macros in a consumer crate.

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

struct Package(PathBuf);

impl Package {
    fn create() -> Result<Self, Box<dyn Error>> {
        let macros = Path::new(env!("CARGO_MANIFEST_DIR"));
        let style = macros.join("../oxiview-style");
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let directory = macros
            .join("../../target/xtask")
            .join(format!("oxi-theme-{}-{nonce}", std::process::id()));
        fs::create_dir_all(directory.join("src"))?;
        let package = Self(directory);
        package.write(
            "Cargo.toml",
            &format!(
                r#"[workspace]
[package]
name = "theme-consumer"
version = "0.0.0"
edition = "2024"
[dependencies]
oxiview-macros = {{ path = {macros:?} }}
[build-dependencies]
oxiview-style = {{ path = {style:?} }}
oxiview-macros = {{ path = {macros:?} }}
"#
            ),
        )?;
        package.write("build.rs", BUILD)?;
        package.write("src/main.rs", MAIN)?;
        package.write("theme.toml", THEME)?;
        package.write("other.toml", "version = 1\n[rules.sidebar]")?;
        package.write("view.oxi", FRAGMENT)?;
        package.write("module.oxi", MODULE)?;
        Ok(package)
    }

    fn write(&self, name: &str, text: &str) -> std::io::Result<()> {
        fs::write(self.0.join(name), text)
    }

    fn cargo(&self, command: &str) -> std::io::Result<Output> {
        Command::new(env!("CARGO"))
            .args([command, "--offline", "--quiet"])
            .current_dir(&self.0)
            .env("CARGO_TARGET_DIR", self.0.join("target"))
            .output()
    }

    fn rejects(&self, expected: &str) -> Result<(), Box<dyn Error>> {
        let output = self.cargo("check")?;
        let errors = String::from_utf8(output.stderr)?;
        assert!(
            !output.status.success() && errors.contains(expected),
            "{errors}"
        );
        Ok(())
    }
}

impl Drop for Package {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const BUILD: &str = r#"
fn main() -> Result<(), Box<dyn std::error::Error>> {
    oxiview_macros::prepare_oxi_theme!("other.toml")?;
    oxiview_macros::prepare_oxi_theme!("theme.toml")
}
"#;
const THEME: &str = "version = 1\npalette = 'linear'\n[rules.toolbar]\nbackground = '@canvas'\n[rules.button]\n[rules.2d]\n[rules.button-primary]\n";
const FRAGMENT: &str = r#"<Node theme_type={"toolbar"} />"#;
const MODULE: &str =
    r#"pub(super) view pair() { <Node theme_variant={("button", "button-primary")} /> }"#;
const MAIN: &str = r#"
extern crate self as oxiview_core;
struct View(String, String);
fn node() -> View { View(String::new(), String::new()) }
impl View {
    fn theme_type(self, role: impl Into<String>) -> Self { View(role.into(), self.1) }
    fn theme_variant(self, base: impl Into<String>, variant: impl Into<String>) -> Self {
        View(base.into(), variant.into())
    }
}
oxiview_macros::oxi_theme!("theme.toml");
mod other { oxiview_macros::oxi_theme!("other.toml"); }
mod named { oxiview_macros::oxi_module!("module.oxi", "theme.toml"); }
fn main() {
    assert_eq!(roles::ROLE_2D.as_str(), "2d");
    assert_eq!(other::roles::SIDEBAR.as_str(), "sidebar");
    let mut calls = 0;
    let mut pair = || { calls += 1; (roles::BUTTON, roles::BUTTON_PRIMARY) };
    let dynamic = oxiview_macros::view!(<Node theme_variant={pair()} />);
    let fragment = oxiview_macros::oxi_view!("view.oxi", "theme.toml");
    let named = named::pair();
    assert_eq!(calls, 1);
    assert_eq!(dynamic.0, named.0);
    assert_eq!(dynamic.1, named.1);
    assert_eq!(fragment.0, roles::TOOLBAR.as_str());
}
"#;

#[test]
fn cargo_tracks_validated_themes_for_constants_and_literal_checks() -> Result<(), Box<dyn Error>> {
    let package = Package::create()?;
    let output = package.cargo("run")?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    package.write("view.oxi", r#"<Node theme_type={"sidebar"} />"#)?;
    package.rejects("view.oxi:1:19: unknown theme_type role \"sidebar\"")?;
    package.write("view.oxi", r#"<Node theme_type={"Bad Role!"} />"#)?;
    package.rejects("view.oxi:1:19: invalid theme_type role \"Bad Role!\"")?;
    package.write("view.oxi", FRAGMENT)?;
    package.write(
        "src/main.rs",
        &MAIN.replace("theme_variant={pair()}", r#"theme_type={"Bad Role!"}"#),
    )?;
    package.rejects("invalid theme_type role \"Bad Role!\"")?;
    package.write("src/main.rs", MAIN)?;
    package.write(
        "module.oxi",
        &MODULE.replace("button-primary", "button-danger"),
    )?;
    package.rejects("module.oxi:1:58: unknown theme_variant role \"button-danger\"")?;
    package.write("module.oxi", MODULE)?;

    for (change, error) in [
        ("opacity = 1.1", "rules.button-primary.opacity"),
        ("text_color = '@absent'", "unknown color token @absent"),
        ("[broken", "theme.toml: theme:"),
        ("[rules.button_primary]", "both generate `BUTTON_PRIMARY`"),
    ] {
        package.write("theme.toml", &format!("{THEME}{change}"))?;
        package.rejects(error)?;
    }
    package.write("theme.toml", &THEME.replace("[rules.2d]", "[rules.3d]"))?;
    package.rejects("cannot find value `ROLE_2D`")?;
    Ok(())
}
