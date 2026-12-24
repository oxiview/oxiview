//! Scoped Windows integration. The receipt selects a fixed identity and
//! known folders. Neither bundle nor journal can supply absolute destinations.

#[cfg(windows)]
mod elevation;
#[cfg(windows)]
mod links;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod protection;
#[cfg(windows)]
mod registry;
#[cfg(windows)]
pub(crate) use elevation::{admin, check_build, elevate, require_admin};
#[cfg(windows)]
pub(crate) use native::{
    apply, check_conflict, check_space, confirm_uninstall, prepare, remove_self, revert, root,
};
#[cfg(windows)]
pub use native::{chinese_locale, show_setup_error};
#[cfg(windows)]
pub(crate) use protection::ensure_protected;

#[cfg(not(windows))]
mod unsupported {
    use crate::Error;
    use oxiview_installer_core::Manifest;
    use std::path::{Path, PathBuf};
    /// Use English on hosts without a Windows display language.
    pub fn chinese_locale() -> bool {
        false
    }
    pub(crate) fn confirm_uninstall() -> bool {
        false
    }
    fn unavailable<T>() -> Result<T, Error> {
        Err(Error::System("installation requires Windows x64".into()))
    }
    pub(crate) fn root(_: &str, _: &str, _: crate::Scope) -> Result<PathBuf, Error> {
        unavailable()
    }
    pub(crate) fn require_admin() -> Result<(), Error> {
        unavailable()
    }
    pub(crate) fn admin() -> Result<bool, Error> {
        unavailable()
    }
    pub(crate) fn check_build(_: u32) -> Result<(), Error> {
        unavailable()
    }
    pub(crate) fn check_conflict(_: &Manifest) -> Result<(), Error> {
        unavailable()
    }
    pub(crate) fn ensure_protected(_: &Path, _: bool) -> Result<(), Error> {
        unavailable()
    }
    pub(crate) fn elevate(_: &str) -> Result<(), Error> {
        unavailable()
    }
    pub(crate) fn check_space(_: &Path, _: u64) -> Result<(), Error> {
        unavailable()
    }
    pub(crate) fn remove_self(_: &Path, _: &Path) -> Result<(), Error> {
        unavailable()
    }
    pub(crate) fn prepare(
        _: &Path,
        _: Option<&Manifest>,
        _: Option<&Manifest>,
    ) -> Result<Vec<u8>, Error> {
        unavailable()
    }
    pub(crate) fn apply(
        _: &Path,
        _: Option<&Manifest>,
        _: Option<&Manifest>,
        _: &[u8],
    ) -> Result<(), Error> {
        unavailable()
    }
    pub(crate) use apply as revert;
}
#[cfg(not(windows))]
pub use unsupported::chinese_locale;
#[cfg(not(windows))]
pub(crate) use unsupported::{
    admin, apply, check_build, check_conflict, check_space, confirm_uninstall, elevate,
    ensure_protected, prepare, remove_self, require_admin, revert, root,
};
