//! Transactional current-user and all-users deployment of verified Windows applications.
//! Run blocking operations on a worker thread. Each product and channel
//! has one reader/writer lock across verification, recovery and activation.

#![cfg_attr(
    all(windows, not(test)),
    expect(
        unsafe_code,
        reason = "Only the Windows adapter uses native shell, security, filesystem and WinHTTP calls"
    )
)]
mod disk;
mod machine;
mod maintenance;
mod online;
mod record;
mod stage;
#[cfg(not(test))]
mod system;
#[cfg(test)]
#[path = "fake.rs"]
mod system;
mod transaction;
mod trust;

use machine::Scope;
pub use machine::{install_interactive, machine_helper};
pub use maintenance::run_maintenance;
#[cfg(not(test))]
pub use system::chinese_locale;
#[cfg(all(windows, not(test)))]
pub use system::show_setup_error;
pub use trust::trust;

use oxiview_installer_core::{Bundle, Manifest, Trust};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Seek},
    path::PathBuf,
};

/// Installation failures returned without interacting with the desktop.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Test-only simulated abrupt process termination.
    #[cfg(test)]
    #[error("simulated interruption")]
    Injected,
    /// The operation stopped before committing a replacement.
    #[error("installation cancelled")]
    Cancelled,
    /// Another installation, repair, rollback or launch is in progress.
    #[error("this installation is busy")]
    Busy,
    /// Disk I/O failed.
    #[error("installer file operation failed: {0}")]
    Io(#[from] std::io::Error),
    /// The package failed structural or signature checks.
    #[error("invalid package: {0}")]
    Package(#[from] oxiview_installer_core::Error),
    /// An installation would conflict with existing files or metadata.
    #[error("installation conflict: {0}")]
    Conflict(&'static str),
    /// A recovery boundary could not be established safely.
    #[error("manual repair required: {0}")]
    NeedsRepair(&'static str),
    /// A platform operation failed.
    #[error("Windows integration failed: {0}")]
    System(String),
    /// The requested operation is unsupported at this entry point.
    #[error(
        "usage: Maintenance.exe --verify | --recover | --rollback | --repair <setup.exe> | --update <https-url> | --uninstall"
    )]
    Usage,
}

/// Intent for an authenticated offline package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMode {
    /// Install or upgrade. An identical installed revision is repaired.
    Install,
    /// Require a matching active installation and reuse its integration settings.
    Repair,
}

/// Effective shortcut choices. A choice may only disable a declared shortcut.
#[must_use]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallOptions {
    /// Create a Start menu shortcut.
    pub start_menu: bool,
    /// Create a shortcut on the corresponding desktop.
    pub desktop_shortcut: bool,
}

impl From<&Manifest> for InstallOptions {
    fn from(manifest: &Manifest) -> Self {
        Self {
            start_menu: manifest.start_menu,
            desktop_shortcut: manifest.desktop_shortcut,
        }
    }
}

/// Worker events. Cancellation stops at the Committing boundary.
#[derive(Clone, Debug, Copy, PartialEq, Eq)]
pub enum Progress {
    /// Validate the incoming package and product identity.
    Validating,
    /// Finish a previous transaction before changing anything else.
    Recovering,
    /// Stage a version in a fresh private directory.
    Staging {
        /// Bytes written so far.
        written: u64,
        /// Total number of uncompressed application bytes.
        total: u64,
    },
    /// Verify the extracted files.
    Verifying,
    /// Publish the version and synchronize Windows integrations.
    Committing,
    /// Remove superseded artifacts matching their receipts.
    Cleaning,
}

/// Result of an installation or maintenance operation.
#[derive(Clone, Debug)]
pub struct Outcome {
    /// The validated installation root.
    pub root: PathBuf,
    /// Some retired files were modified or could not yet be removed.
    pub pending_cleanup: bool,
}

/// Compute the fixed, scope-specific location without writing files.
///
/// # Errors
///
/// Returns an error for malformed identity or unavailable Windows profile.
pub fn install_root(manifest: &Manifest) -> Result<PathBuf, Error> {
    manifest.validate()?;
    system::check_build(manifest.minimum_build)?;
    system::root(&manifest.id, &manifest.channel, Scope::of(manifest)?)
}

/// Retry an interrupted transaction or deferred removal using a verified
/// setup package, even after the installed maintenance entry has retired.
/// This operation never stages or installs the supplied release.
///
/// # Errors
/// Returns an error on signature, scope, elevation, lock or journal failures.
pub fn recover<R: Read + Seek>(bundle: &Bundle<R>) -> Result<Outcome, Error> {
    recover_with_policy(bundle, trust()?)
}

fn recover_with_policy<R: Read + Seek>(
    bundle: &Bundle<R>,
    policy: Trust,
) -> Result<Outcome, Error> {
    let manifest = bundle.manifest();
    manifest.verify(&bundle.proof(), policy)?;
    let scope = Scope::of(manifest)?;
    scope.require_signature(policy)?;
    let root = install_root(manifest)?;
    if disk::inspect(&root)?.is_none() {
        return Ok(Outcome {
            root,
            pending_cleanup: false,
        });
    }
    if scope == Scope::Machine {
        system::require_admin()?;
        system::ensure_protected(&root, false)?;
    }
    disk::Guard::acquire(root, policy)?.recover()
}

/// Install or repair on a worker thread. The callback runs synchronously on
/// this thread and may post owned progress events to an application endpoint.
///
/// # Errors
///
/// Rejects invalid signatures, path collisions, prohibited upgrades and busy
/// installations. On failure before commit the previous state is restored or
/// a durable recovery record is preserved. Late cleanup can be retried.
pub fn install<R: Read + Seek>(
    bundle: &mut Bundle<R>,
    mode: InstallMode,
    options: InstallOptions,
    cancel: impl Fn() -> bool,
    progress: impl FnMut(Progress),
) -> Result<Outcome, Error> {
    deploy(bundle, mode, options, cancel, progress, trust()?)
}

fn deploy<R: Read + Seek>(
    bundle: &mut Bundle<R>,
    mode: InstallMode,
    options: InstallOptions,
    cancel: impl Fn() -> bool,
    mut progress: impl FnMut(Progress),
    trust: Trust,
) -> Result<Outcome, Error> {
    progress(Progress::Validating);
    if cancel() {
        return Err(Error::Cancelled);
    }
    bundle.manifest().verify(&bundle.proof(), trust)?;
    let scope = Scope::of(bundle.manifest())?;
    scope.require_signature(trust)?;
    let root = install_root(bundle.manifest())?;
    system::check_conflict(bundle.manifest())?;
    if scope == Scope::Machine {
        system::require_admin()?;
        system::ensure_protected(&root, true)?;
    }
    let guard = disk::Guard::acquire(root, trust)?;
    progress(Progress::Recovering);
    guard.install(bundle, mode, options, &cancel, &mut progress)
}

#[cfg(test)]
mod tests;
