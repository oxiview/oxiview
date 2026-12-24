//! Map declarative TOML to a versioned manifest, with closed configuration fields.

use crate::{Error, invalid, sources};
use oxiview_installer_core::{Manifest, validate_path};
use serde::Deserialize;
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Project {
    pub(super) app: App,
    #[serde(default)]
    pub(super) windows: Windows,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct App {
    id: String,
    name: String,
    publisher: String,
    version: String,
    revision: u64,
    #[serde(default = "stable")]
    channel: String,
    pub(super) binary: String,
}
fn stable() -> String {
    "stable".into()
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct Windows {
    scope: Option<String>,
    #[serde(default)]
    pub(super) resources: Vec<String>,
    start_menu: Option<bool>,
    desktop_shortcut: Option<bool>,
    retain_previous: Option<u8>,
    #[serde(default)]
    installer: Installer,
}
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Installer {
    template: Option<String>,
    locales: Option<Vec<String>>,
    accent: Option<String>,
    license: Option<String>,
    renderer: Option<String>,
}

pub(super) fn read(path: &Path) -> Result<(PathBuf, Project), Error> {
    let input = bounded(path, 1024 * 1024)?;
    let project: Project =
        toml::from_str(&input).map_err(|e| invalid(format!("invalid oxiview.toml: {e}")))?;
    let root = path
        .canonicalize()?
        .parent()
        .ok_or_else(|| invalid("missing config directory"))?
        .to_path_buf();
    Ok((root, project))
}

impl Project {
    pub(super) fn manifest(self, root: &Path, key: Option<&Path>) -> Result<Manifest, Error> {
        let app = self.app;
        let windows = self.windows;
        let ui = windows.installer;
        if ui.renderer.as_deref().is_some_and(|r| r != "cpu") {
            return Err(invalid("only CPU setup templates are supported"));
        }
        if app.binary.is_empty()
            || app.binary.contains('/')
            || app.binary.to_ascii_lowercase().ends_with(".exe")
        {
            return Err(invalid("app.binary must be the executable stem"));
        }
        let entrypoint = format!("{}.exe", app.binary);
        validate_path(&entrypoint)?;
        let license = ui
            .license
            .map(|text| {
                let file = sources::resource(root, &text)?;
                sources::exclude_key(&file, key)?;
                bounded(&file, 128 * 1024)
            })
            .transpose()?;
        let defaults = Manifest::default();
        Ok(Manifest {
            id: app.id,
            name: app.name,
            publisher: app.publisher,
            version: app.version,
            revision: app.revision,
            channel: app.channel,
            entrypoint,
            scope: windows.scope.unwrap_or(defaults.scope),
            start_menu: windows.start_menu.unwrap_or(defaults.start_menu),
            desktop_shortcut: windows
                .desktop_shortcut
                .unwrap_or(defaults.desktop_shortcut),
            retain_previous: windows.retain_previous.unwrap_or(defaults.retain_previous),
            template: ui.template.unwrap_or(defaults.template),
            locales: ui.locales.unwrap_or(defaults.locales),
            license,
            accent: ui.accent,
            ..defaults
        })
    }
}
fn bounded(path: &Path, limit: u64) -> Result<String, Error> {
    let mut text = String::new();
    File::open(path)?
        .take(limit + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > limit {
        return Err(invalid("text file exceeds allowed size"));
    }
    Ok(text)
}
