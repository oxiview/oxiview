//! Paths are rooted in scope-specific known folders. Check every
//! component again before use. Only create new application files. Replacement
//! is reserved for verified state records on the same filesystem.

use crate::{Error, Outcome};
use oxiview_installer_core::{FileSpec, Trust, sha256};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{self, ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const RECORD_LIMIT: u64 = 40 * 1024 * 1024;
pub(super) const LAUNCHER: &str = "Launcher.exe";

#[must_use]
pub(super) struct Guard {
    pub(super) root: PathBuf,
    pub(super) trust: Trust,
    _lock: File,
    _parent: DirectoryLease,
}

impl Guard {
    pub(super) fn acquire(root: PathBuf, trust: Trust) -> Result<Self, Error> {
        Self::lock(root, trust, false)
    }

    pub(super) fn reader(root: PathBuf, trust: Trust) -> Result<Self, Error> {
        Self::lock(root, trust, true)
    }

    fn lock(root: PathBuf, trust: Trust, reader: bool) -> Result<Self, Error> {
        if !root.is_absolute() {
            return Err(Error::Conflict("expected an absolute system location"));
        }
        let parent = root
            .parent()
            .ok_or(Error::Conflict("missing product directory"))?;
        let channel = root
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or(Error::Conflict("missing channel directory"))?;
        let parent_lease = if reader {
            protect(parent)?
        } else {
            ensure(parent)?
        };
        // A persistent empty lock outside the removable channel prevents an
        // unlink/reopen race between the last uninstaller and a new installer.
        let lock = parent.join(format!(".{channel}.oxiview.lock"));
        inspect(&lock)?;
        let mut open = OpenOptions::new();
        open.create(!reader)
            .truncate(false)
            .read(true)
            .write(!reader);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // Do not allow an active lock to be deleted or replaced on Windows.
            use windows_sys::Win32::Storage::FileSystem::{
                FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE,
            };
            open.share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        }
        let file = open.open(lock)?;
        check_metadata(&file.metadata()?)?;
        if reader {
            file.try_lock_shared()
        } else {
            file.try_lock()
        }
        .map_err(|e| match e {
            fs::TryLockError::WouldBlock => Error::Busy,
            fs::TryLockError::Error(e) => Error::Io(e),
        })?;
        inspect(&root)?;
        Ok(Self {
            root,
            trust,
            _lock: file,
            _parent: parent_lease,
        })
    }

    pub(super) fn outcome(&self, pending_cleanup: bool) -> Outcome {
        Outcome {
            root: self.root.clone(),
            pending_cleanup,
        }
    }
    pub(super) fn state(&self, file: &str) -> PathBuf {
        self.root.join("state").join(file)
    }
}

fn check_metadata(meta: &Metadata) -> Result<(), Error> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(Error::Conflict("reparse point in installation path"));
        }
    }
    if !meta.is_file() && !meta.is_dir() {
        return Err(Error::Conflict("link or special file in installation path"));
    }
    Ok(())
}

fn metadata(path: &Path) -> Result<Option<Metadata>, Error> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            check_metadata(&meta)?;
            Ok(Some(meta))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::Io(e)),
    }
}

pub(super) fn inspect(path: &Path) -> Result<Option<Metadata>, Error> {
    let components: Vec<_> = path.ancestors().collect();
    for ancestor in components
        .iter()
        .rev()
        .take(components.len().saturating_sub(1))
    {
        if ancestor.has_root() && metadata(ancestor)?.is_none() {
            return Ok(None);
        }
    }
    metadata(path)
}

/// Prevent a checked directory being renamed or swapped for a junction
/// while a Windows file operation uses one of its descendants.
#[must_use]
pub(super) struct DirectoryLease {
    #[cfg(windows)]
    handles: Vec<File>,
}

impl DirectoryLease {
    fn acquire(path: &Path, create: bool) -> Result<Self, Error> {
        let ancestors: Vec<_> = path.ancestors().collect();
        let mut pins = Self {
            #[cfg(windows)]
            handles: Vec::new(),
        };
        for ancestor in ancestors.into_iter().rev().filter(|p| p.has_root()) {
            if create && metadata(ancestor)?.is_none() {
                match fs::create_dir(ancestor) {
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                    result => result?,
                }
            }
            pins.pin(ancestor)?;
        }
        Ok(pins)
    }

    #[cfg(windows)]
    fn pin(&mut self, path: &Path) -> Result<(), Error> {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        let handle = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .open(path)?;
        let attrs = handle.metadata()?;
        check_metadata(&attrs)?;
        if !attrs.is_dir() {
            return Err(Error::Conflict("expected a directory"));
        }
        self.handles.push(handle);
        Ok(())
    }

    #[cfg(not(windows))]
    fn pin(&mut self, path: &Path) -> Result<(), Error> {
        if !metadata(path)?.is_some_and(|m| m.is_dir()) {
            return Err(Error::Conflict("expected a directory"));
        }
        Ok(())
    }
}

pub(super) fn ensure(path: &Path) -> Result<DirectoryLease, Error> {
    DirectoryLease::acquire(path, true)
}

pub(super) fn protect(path: &Path) -> Result<DirectoryLease, Error> {
    DirectoryLease::acquire(path, false)
}

fn protect_parent(path: &Path) -> Result<DirectoryLease, Error> {
    protect(
        path.parent()
            .ok_or(Error::Conflict("missing parent directory"))?,
    )
}

pub(super) fn move_file(source: &Path, destination: &Path) -> Result<(), Error> {
    let _source = protect_parent(source)?;
    let _target = protect_parent(destination)?;
    inspect(source)?;
    if inspect(destination)?.is_some() {
        return Err(Error::Conflict("move destination occupied"));
    }
    Ok(fs::rename(source, destination)?)
}

pub(super) fn matches(path: &Path, spec: &FileSpec) -> Result<bool, Error> {
    if !inspect(path)?.is_some_and(|m| m.is_file() && m.len() == spec.size) {
        return Ok(false);
    }
    Ok(sha256(File::open(path)?.take(spec.size.saturating_add(1)))? == spec.sha256)
}

pub(super) fn verify(path: &Path, spec: &FileSpec) -> Result<(), Error> {
    if matches(path, spec)? {
        Ok(())
    } else {
        Err(Error::NeedsRepair("missing or modified installed file"))
    }
}

pub(super) fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, Error> {
    let Some(meta) = inspect(path)? else {
        return Ok(None);
    };
    if !meta.is_file() || meta.len() > RECORD_LIMIT {
        return Err(Error::NeedsRepair("invalid state file size or kind"));
    }
    let mut data = Vec::new();
    File::open(path)?
        .take(RECORD_LIMIT + 1)
        .read_to_end(&mut data)?;
    if data.len() as u64 > RECORD_LIMIT {
        return Err(Error::NeedsRepair("oversized state file"));
    }
    serde_json::from_slice(&data)
        .map(Some)
        .map_err(|_| Error::NeedsRepair("invalid state record"))
}

pub(super) fn write<T: Serialize>(path: &Path, record: &T) -> Result<(), Error> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let data =
        serde_json::to_vec(record).map_err(|_| Error::NeedsRepair("state encoding failed"))?;
    if data.len() as u64 > RECORD_LIMIT {
        return Err(Error::Conflict("state exceeds journal limit"));
    }
    let _parent = protect_parent(path)?;
    inspect(path)?;
    let temporary = path.with_extension(format!(
        "tmp-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = File::create_new(&temporary)?;
    let result = (|| {
        file.write_all(&data)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    Ok(result?)
}

pub(super) fn remove(path: &Path) -> Result<(), Error> {
    if inspect(path)?.is_some() {
        let _parent = protect_parent(path)?;
        fs::remove_file(path)?;
    }
    Ok(())
}

pub(super) fn prune(path: &Path) -> Result<(), Error> {
    if inspect(path)?.is_none() {
        return Ok(());
    }
    let _parent = protect_parent(path)?;
    match fs::remove_dir(path) {
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
            ) =>
        {
            Ok(())
        }
        result => Ok(result?),
    }
}
