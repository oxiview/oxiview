//! Scope-specific integration. All destinations are derived from a
//! validated identity. A rollback only reverses values still owned by this turn.

use super::{
    links::{self, Change, Location},
    registry,
};
use crate::{Error, Scope};
use oxiview_installer_core::{Manifest, validate_path};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    ptr,
};
use windows::Win32::UI::Shell::{FOLDERID_ProgramFilesX64, FOLDERID_UserProgramFiles};
use windows_sys::{
    Win32::{
        Globalization::GetUserDefaultUILanguage,
        Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, GetDiskFreeSpaceExW},
        UI::WindowsAndMessaging::{IDYES, MB_DEFBUTTON2, MB_ICONQUESTION, MB_YESNO, MessageBoxW},
    },
    core::w,
};

/// Whether the current user's Windows UI language is Chinese.
pub fn chinese_locale() -> bool {
    // SAFETY: Reads the calling user's scalar language identifier.
    unsafe { GetUserDefaultUILanguage() & 0x3ff == 4 }
}
/// Report a failure that prevented an interactive installer window from opening.
pub fn show_setup_error(reason: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONERROR;
    let message: Vec<_> = reason.encode_utf16().chain([0]).collect();
    let title = if chinese_locale() {
        w!("安装失败")
    } else {
        w!("Setup failed")
    };
    // SAFETY: Both strings are terminated UTF-16 values kept alive during this synchronous call.
    unsafe {
        MessageBoxW(ptr::null_mut(), message.as_ptr(), title, MB_ICONERROR);
    }
}
pub(crate) fn confirm_uninstall() -> bool {
    let message = if chinese_locale() {
        w!("卸载此应用？将保留用户数据。")
    } else {
        w!("Uninstall this application? User data will be kept.")
    };
    // SAFETY: Static terminated strings and a synchronous, unowned confirmation.
    unsafe {
        MessageBoxW(
            ptr::null_mut(),
            message,
            w!("oxiview"),
            MB_ICONQUESTION | MB_YESNO | MB_DEFBUTTON2,
        ) == IDYES
    }
}

pub(super) fn check_directory(path: &Path) -> Result<(), Error> {
    use std::path::{Component, Prefix};
    if !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)))
        || !path.is_absolute()
    {
        return Err(Error::Conflict("expected a local Windows profile"));
    }
    for parent in path.ancestors() {
        match fs::symlink_metadata(parent) {
            Ok(meta)
                if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 =>
            {
                return Err(Error::Conflict("redirected installation directory"));
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(())
}

pub(crate) fn root(id: &str, channel: &str, scope: Scope) -> Result<PathBuf, Error> {
    for part in [id, channel] {
        validate_path(part)?;
        if part.contains('/') || part.len() > 96 {
            return Err(Error::Conflict("invalid identity"));
        }
    }
    let base = links::known(&FOLDERID_ProgramFilesX64)?;
    let dir = match scope {
        Scope::User => {
            let programs = links::known(&FOLDERID_UserProgramFiles)?;
            if programs
                .to_string_lossy()
                .to_lowercase()
                .starts_with(&base.to_string_lossy().to_lowercase())
            {
                return Err(Error::Conflict(
                    "user programs folder overlaps Program Files",
                ));
            }
            programs
        }
        Scope::Machine => base.join("Oxiview Apps"),
    }
    .join(id)
    .join(channel);
    check_directory(&dir)?;
    Ok(dir)
}

pub(crate) fn check_space(dir: &Path, bytes: u64) -> Result<(), Error> {
    let mut free = 0;
    let parent = dir
        .ancestors()
        .find(|p| p.is_dir())
        .ok_or(Error::Conflict("missing volume"))?;
    let path: Vec<_> = parent.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: Null-terminated local path and writable output for the caller's quota.
    if unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, ptr::null_mut(), ptr::null_mut()) }
        == 0
    {
        return Err(io::Error::last_os_error().into());
    }
    if bytes > free {
        return Err(Error::System("insufficient disk space".into()));
    }
    Ok(())
}

const NAMES: [&str; 8] = [
    "InstallLocation",
    "UninstallString",
    "QuietUninstallString",
    "DisplayName",
    "Publisher",
    "DisplayVersion",
    "OxiviewStartMenu",
    "OxiviewDesktop",
];
type Fields = [Option<String>; 8];

fn values(dir: &Path, manifest: Option<&Manifest>) -> Result<Fields, Error> {
    let Some(m) = manifest else {
        return Ok(Default::default());
    };
    let path = dir
        .to_str()
        .ok_or(Error::Conflict("unsupported profile path"))?;
    let cmd = format!(r#""{path}\Maintenance.exe" --uninstall"#);
    Ok([
        Some(path.into()),
        Some(cmd.clone()),
        Some(format!("{cmd} --silent")),
        Some(m.name.clone()),
        Some(m.publisher.clone()),
        Some(m.version.clone()),
        None,
        None,
    ])
}

fn identity<'a>(
    dir: &Path,
    old: Option<&'a Manifest>,
    new: Option<&'a Manifest>,
) -> Result<(&'a Manifest, registry::Registration), Error> {
    let m = new
        .or(old)
        .ok_or(Error::Conflict("missing product identity"))?;
    let scope = Scope::of(m)?;
    if root(&m.id, &m.channel, scope)? != dir {
        return Err(Error::Conflict("installation root changed"));
    }
    Ok((m, registration(m, scope)))
}

fn registration(m: &Manifest, scope: Scope) -> registry::Registration {
    registry::Registration {
        scope,
        key: format!(
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\oxiview.{}!{}",
            m.id, m.channel
        ),
    }
}

pub(crate) fn check_conflict(m: &Manifest) -> Result<(), Error> {
    let other = match Scope::of(m)? {
        Scope::Machine => Scope::User,
        Scope::User => Scope::Machine,
    };
    if registry::exists(&registration(m, other))?
        || crate::disk::inspect(&root(&m.id, &m.channel, other)?.join("state/active.json"))?
            .is_some()
    {
        return Err(Error::Conflict(
            "this channel is installed under another scope",
        ));
    }
    for scope in [Scope::User, Scope::Machine] {
        let marker = registry::Registration {
            scope,
            key: format!(r"Software\oxiview\MSI\{}\{}", m.id, m.channel),
        };
        if registry::read(&marker, "InstallLocation")?.is_some() {
            return Err(Error::Conflict(
                "this channel is managed by Windows Installer",
            ));
        }
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    before: Fields,
    after: Fields,
    links: Vec<Change>,
}

pub(crate) fn prepare(
    dir: &Path,
    old: Option<&Manifest>,
    new: Option<&Manifest>,
) -> Result<Vec<u8>, Error> {
    let (m, key) = identity(dir, old, new)?;
    if old.is_none() {
        check_conflict(m)?;
    }
    if old.is_none() && registry::exists(&key)? {
        return Err(Error::Conflict("uninstall entry already exists"));
    }
    let expected = values(dir, old)?;
    let mut before: Fields = Default::default();
    let mut after = values(dir, new)?;
    for (i, name) in NAMES.iter().enumerate() {
        before[i] = registry::read(&key, name)?;
        if i < 6 && before[i].is_some() && before[i] != expected[i] {
            if new.is_some() {
                return Err(Error::Conflict("uninstall entry changed externally"));
            }
            after[i] = before[i].clone();
        }
    }
    let mut links = Vec::new();
    for (i, location) in [Location::Start, Location::Desktop].into_iter().enumerate() {
        if let Some(change) = Change::prepare(location, dir, &key, m, old, new)? {
            after[i + 6] = change.digest()?;
            links.push(change);
        }
    }
    serde_json::to_vec(&Snapshot {
        before,
        after,
        links,
    })
    .map_err(|e| Error::System(e.to_string()))
}

fn reconcile(
    dir: &Path,
    old: Option<&Manifest>,
    new: Option<&Manifest>,
    data: &[u8],
    reverse: bool,
) -> Result<(), Error> {
    let (m, key) = identity(dir, old, new)?;
    // Recheck after publishing the selector. Concurrent user and machine
    // installers cannot both pass this point with a conflicting selector.
    if old.is_none() && !reverse {
        check_conflict(m)?;
    }
    let snapshot: Snapshot = serde_json::from_slice(data)
        .map_err(|_| Error::NeedsRepair("corrupt integration journal"))?;
    let expected_before = values(dir, old)?;
    let expected_after = values(dir, new)?;
    for i in 0..6 {
        if snapshot.before[i] != snapshot.after[i]
            && ((snapshot.before[i].is_some() && snapshot.before[i] != expected_before[i])
                || snapshot.after[i] != expected_after[i])
        {
            return Err(Error::NeedsRepair(
                "uninstall journal does not match the signed release",
            ));
        }
    }
    for link in &snapshot.links {
        link.apply(m, reverse)?;
    }
    let (from, to) = if reverse {
        (&snapshot.after, &snapshot.before)
    } else {
        (&snapshot.before, &snapshot.after)
    };
    for (i, name) in NAMES.iter().enumerate() {
        if from[i] == to[i] {
            continue;
        }
        let current = registry::read(&key, name)?;
        if current == to[i] {
            continue;
        }
        if current != from[i] {
            return Err(Error::NeedsRepair(
                "uninstall value changed during installation",
            ));
        }
        registry::write(&key, name, to[i].as_deref())?;
    }
    if to.iter().all(Option::is_none) {
        registry::prune(&key)?;
    }
    Ok(())
}

pub(crate) fn apply(
    dir: &Path,
    old: Option<&Manifest>,
    new: Option<&Manifest>,
    data: &[u8],
) -> Result<(), Error> {
    reconcile(dir, old, new, data, false)
}
pub(crate) fn revert(
    dir: &Path,
    old: Option<&Manifest>,
    new: Option<&Manifest>,
    data: &[u8],
) -> Result<(), Error> {
    reconcile(dir, old, new, data, true)
}

pub(crate) fn remove_self(path: &Path, retired: &Path) -> Result<(), Error> {
    if fs::canonicalize(path)? != fs::canonicalize(std::env::current_exe()?)? {
        return Err(Error::Conflict("unexpected maintenance path"));
    }
    if fs::remove_file(path).is_ok() {
        return Ok(());
    }
    // The running image may remain mapped until exit. Never replace a
    // pre-existing file. The committed receipt allows a later cleanup retry.
    let _parent = crate::disk::protect(retired.parent().ok_or(Error::Usage)?)?;
    let terminated = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    // SAFETY: Owned source and same-volume destination are live terminated
    // strings. MoveFileW refuses an existing entry, even if it appeared late.
    if unsafe {
        windows_sys::Win32::Storage::FileSystem::MoveFileW(
            terminated(path).as_ptr(),
            terminated(retired).as_ptr(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error().into());
    }
    fs::remove_file(retired)?;
    Ok(())
}
