//! Hermetic system integration model for restart and compensation exercises.
use crate::{Error, transaction::Boundary};
use oxiview_installer_core::Manifest;
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
};

thread_local! {
    pub(super) static BASE: RefCell<PathBuf>=RefCell::default();
    pub(super) static BREAKPOINT: Cell<Option<Boundary>>=const{Cell::new(None)};
    pub(super) static REGISTRATION: Cell<Option<u64>>=const{Cell::new(None)};
    pub(super) static FAIL:Cell<bool>=const{Cell::new(false)};
    pub(super) static FULL:Cell<bool>=const{Cell::new(false)};
}

pub(super) fn interrupt(boundary: Boundary) -> bool {
    if BREAKPOINT.get() != Some(boundary) {
        return false;
    }
    BREAKPOINT.set(None);
    true
}
pub(super) fn root(id: &str, channel: &str, _: crate::Scope) -> Result<PathBuf, Error> {
    Ok(BASE.with_borrow(|p| p.join(id).join(channel)))
}
pub(super) fn check_space(_: &Path, _: u64) -> Result<(), Error> {
    if FULL.get() {
        return Err(Error::System("disk full".into()));
    }
    Ok(())
}
pub(super) fn prepare(
    _: &Path,
    _: Option<&Manifest>,
    _: Option<&Manifest>,
) -> Result<Vec<u8>, Error> {
    Ok(vec![3])
}
pub(super) fn apply(
    _: &Path,
    _: Option<&Manifest>,
    new: Option<&Manifest>,
    _: &[u8],
) -> Result<(), Error> {
    REGISTRATION.set(new.map(|m| m.revision));
    if FAIL.get() {
        return Err(Error::System("registration failure".into()));
    }
    Ok(())
}
pub(super) fn revert(
    _: &Path,
    old: Option<&Manifest>,
    _: Option<&Manifest>,
    _: &[u8],
) -> Result<(), Error> {
    REGISTRATION.set(old.map(|m| m.revision));
    Ok(())
}
pub(super) fn confirm_uninstall() -> bool {
    false
}
pub(super) fn remove_self(_: &Path, _: &Path) -> Result<(), Error> {
    Err(Error::Conflict("test runner cannot be removed"))
}

pub(super) fn require_admin() -> Result<(), Error> {
    Err(Error::Usage)
}
pub(super) fn admin() -> Result<bool, Error> {
    Ok(false)
}
pub(super) fn check_build(_: u32) -> Result<(), Error> {
    Ok(())
}
pub(super) fn check_conflict(_: &Manifest) -> Result<(), Error> {
    Ok(())
}
pub(super) fn ensure_protected(_: &Path, _: bool) -> Result<(), Error> {
    Ok(())
}
pub(super) fn elevate(_: &str) -> Result<(), Error> {
    Err(Error::Usage)
}
