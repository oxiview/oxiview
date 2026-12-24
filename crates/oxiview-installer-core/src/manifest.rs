//! Immutable package identity and deployment policy. Signed data consists
//! only of struct fields, vectors and scalar values in declaration order.

use crate::{Error, path, proof, validate_path};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// File name reserved for the small maintenance executable.
pub const MAINTENANCE_PATH: &str = "Maintenance.exe";
/// Maximum uncompressed manifest size, in bytes.
pub const MAX_MANIFEST_BYTES: usize = 4 * 1024 * 1024;
/// Maximum number of application files.
pub const MAX_FILES: usize = 8192;
/// Maximum compressed or expanded payload size, in bytes.
pub const MAX_PAYLOAD_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Number of rollback slots supported by format v1.
pub const MAX_RETAIN_PREVIOUS: u8 = 1;

/// One regular file, named relative to its application version directory.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[must_use]
pub struct FileSpec {
    /// Validated Windows path with forward slashes.
    pub path: String,
    /// Expanded length in bytes.
    pub size: u64,
    /// Lowercase hexadecimal SHA-256 over the original file bytes.
    pub sha256: String,
}

/// Signed offline release metadata for a Windows x64 application.
/// Defaults describe a development identity. Supply all file and archive digests before use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Container schema revision.
    pub format_version: u32,
    /// Minimum compatible launcher and maintenance protocol.
    pub maintenance_version: u32,
    /// Windows processor architecture.
    pub architecture: String,
    /// Earliest supported Windows build.
    pub minimum_build: u32,
    /// Installation scope. User and machine deployments use separate owners.
    pub scope: String,
    /// Stable application identifier, independent of its display name.
    pub id: String,
    /// Application display name.
    pub name: String,
    /// Publisher label, never used as a verification key.
    pub publisher: String,
    /// Human-readable semantic version.
    pub version: String,
    /// Monotonic release sequence in the selected channel.
    pub revision: u64,
    /// Distribution channel identity.
    pub channel: String,
    /// Executable path below the active version.
    pub entrypoint: String,
    /// Sorted inventory of the regular files in the portable payload.
    pub files: Vec<FileSpec>,
    /// Binary shared by the launcher and maintenance entries outside the application payload.
    pub maintenance: FileSpec,
    /// Compressed archive length in bytes.
    pub payload_size: u64,
    /// Lowercase hexadecimal SHA-256 digest of the complete ZIP.
    pub payload_sha256: String,
    /// Request a Start menu shortcut.
    pub start_menu: bool,
    /// Request a desktop shortcut.
    pub desktop_shortcut: bool,
    /// Number of previous versions to keep for rollback.
    pub retain_previous: u8,
    /// Installation page template.
    pub template: String,
    /// Supported BCP 47 UI locales ordered by preference.
    pub locales: Vec<String>,
    /// Optional brand color in #RRGGBB sRGB.
    pub accent: Option<String>,
    /// Optional embedded UTF-8 license text.
    pub license: Option<String>,
}

impl Default for Manifest {
    fn default() -> Self {
        Self {
            format_version: 1,
            maintenance_version: 1,
            architecture: "x86_64".into(),
            minimum_build: 19045,
            scope: "user".into(),
            id: "org.oxiview.example".into(),
            name: "Example".into(),
            publisher: "Example Studio".into(),
            version: "1.0.0".into(),
            revision: 1,
            channel: "stable".into(),
            entrypoint: "example.exe".into(),
            files: vec![],
            maintenance: FileSpec::default(),
            payload_size: 0,
            payload_sha256: String::new(),
            start_menu: true,
            desktop_shortcut: false,
            retain_previous: 1,
            template: "compact".into(),
            locales: vec!["en-US".into()],
            accent: None,
            license: None,
        }
    }
}

impl Manifest {
    /// Validates the v1 installation and file model, independent of any OS state.
    ///
    /// # Errors
    /// Rejects unsupported policy, unsafe paths, duplicate names, missing files and invalid sizes.
    pub fn validate(&self) -> Result<(), Error> {
        self.validate_portable()?;
        if self.maintenance.path != MAINTENANCE_PATH
            || self.maintenance.size == 0
            || self.maintenance.size > 64 * 1024 * 1024
            || self.payload_size == 0
            || self.payload_size > MAX_PAYLOAD_BYTES
        {
            return Err(Error::Invalid("invalid archive or maintenance binary size"));
        }
        proof::decode::<32>(&self.maintenance.sha256)?;
        proof::decode::<32>(&self.payload_sha256)?;
        Ok(())
    }

    /// Validates product options and inventory before ZIP assembly.
    ///
    /// # Errors
    /// Rejects invalid identities, unsupported options and conflicting file names.
    pub fn validate_portable(&self) -> Result<(), Error> {
        if self.format_version != 1
            || self.maintenance_version != 1
            || self.architecture != "x86_64"
            || self.minimum_build != 19045
            || !matches!(self.scope.as_str(), "user" | "machine")
            || self.retain_previous > MAX_RETAIN_PREVIOUS
        {
            return Err(Error::Invalid("unsupported Windows installation policy"));
        }
        if !path::identity(&self.id)
            || !path::identity(&self.channel)
            || !label(&self.publisher)
            || !label(&self.name)
            || self.revision == 0
            || self.version.len() > 96
            || semver::Version::parse(&self.version).is_err()
        {
            return Err(Error::Invalid(
                "invalid product identity or semantic version",
            ));
        }
        self.validate_ui()?;
        self.validate_inventory()
    }
    /// Exact bytes accepted by the v1 signer and verifier.
    ///
    /// # Errors
    /// Rejects invalid, oversized or unencodable manifests.
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let bytes = serde_json::to_vec(self).map_err(|_| Error::Invalid("manifest encoding"))?;
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err(Error::Invalid("oversized manifest"));
        }
        Ok(bytes)
    }
    fn validate_ui(&self) -> Result<(), Error> {
        if self.template != "compact"
            || !(1..=2).contains(&self.locales.len())
            || self
                .locales
                .iter()
                .any(|l| !matches!(l.as_str(), "en-US" | "zh-CN"))
            || (self.locales.len() == 2 && self.locales.first() == self.locales.last())
            || self.accent.as_ref().is_some_and(|c| {
                c.len() != 7
                    || !c.starts_with('#')
                    || !c.bytes().skip(1).all(|v| v.is_ascii_hexdigit())
            })
            || self
                .license
                .as_ref()
                .is_some_and(|l| l.is_empty() || l.len() > 128 * 1024 || l.contains('\0'))
        {
            return Err(Error::Invalid(
                "invalid template, locale, accent color or license",
            ));
        }
        Ok(())
    }
    fn validate_inventory(&self) -> Result<(), Error> {
        let mut names = BTreeMap::new();
        let mut expanded = 0;
        if self.files.len() > MAX_FILES || self.files.windows(2).any(|f| f[0].path >= f[1].path) {
            return Err(Error::Invalid("expected sorted unique file inventory"));
        }
        for file in &self.files {
            validate_path(&file.path)?;
            proof::decode::<32>(&file.sha256)?;
            expanded = add_size(expanded, file.size)?;
            let upper = file.path.to_uppercase();
            if names.insert(upper.clone(), None).is_some() {
                return Err(Error::Invalid("file collision"));
            }
            if matches!(
                upper.split('/').next(),
                Some("MAINTENANCE.EXE" | "LAUNCHER.EXE")
            ) {
                return Err(Error::Invalid("reserved installation path"));
            }
            let mut ancestor = file.path.as_str();
            while let Some((parent, _)) = ancestor.rsplit_once('/') {
                if *names.entry(parent.to_uppercase()).or_insert(Some(parent)) != Some(parent) {
                    return Err(Error::Invalid("file/directory collision"));
                }
                ancestor = parent;
            }
        }
        if !self.entrypoint.to_ascii_lowercase().ends_with(".exe")
            || !self
                .files
                .iter()
                .any(|f| f.path == self.entrypoint && f.size > 0)
        {
            return Err(Error::Invalid("missing executable entrypoint"));
        }
        Ok(())
    }
}

fn label(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(char::is_control)
}
fn add_size(total: u64, n: u64) -> Result<u64, Error> {
    total
        .checked_add(n)
        .filter(|&v| v <= MAX_PAYLOAD_BYTES)
        .ok_or(Error::Invalid("expanded file budget exceeded"))
}
