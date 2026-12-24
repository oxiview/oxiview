//! Shell links are composed in a memory stream. Journal entries contain the
//! before and after images, never a writable path sourced from a bundle.

use super::registry;
use crate::Error;
use oxiview_installer_core::{Manifest, sha256};
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsString,
    fs,
    io::{ErrorKind, Write},
    os::windows::{ffi::OsStringExt, fs::MetadataExt},
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize, IPersistStream, STREAM_SEEK_END, STREAM_SEEK_SET,
        },
        UI::Shell::{
            FOLDERID_CommonPrograms, FOLDERID_Desktop, FOLDERID_Programs, FOLDERID_PublicDesktop,
            IShellLinkW, KF_FLAG_DONT_VERIFY, SHCreateMemStream, SHGetKnownFolderPath, ShellLink,
        },
    },
    core::{GUID, HSTRING, Interface},
};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

const MAX_LINK: u64 = 64 * 1024;
fn shell_error(error: windows::core::Error) -> Error {
    Error::System(error.to_string())
}

pub(super) fn known(id: &GUID) -> Result<PathBuf, Error> {
    // SAFETY: The ID names a Shell known folder. The current user's token
    // is implicit and the returned UTF-16 string uses the COM task allocator.
    let path =
        unsafe { SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None) }.map_err(shell_error)?;
    if path.is_null() {
        return Err(Error::System("missing Windows known folder".into()));
    }
    // SAFETY: Copy before releasing the successful call's terminated PWSTR.
    let owned = unsafe { OsString::from_wide(path.as_wide()) };
    // SAFETY: No outstanding borrow remains. The pointer belongs to this call.
    unsafe { CoTaskMemFree(Some(path.0.cast())) };
    Ok(owned.into())
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: Balances the successful initialization on this same worker.
        unsafe { CoUninitialize() };
    }
}

fn render(root: &Path, description: &str) -> Result<Vec<u8>, Error> {
    // SAFETY: Setup workers and maintenance enter their apartment before using
    // COM and drop every local interface before uninitialization.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() }.map_err(shell_error)?;
    let _apartment = Apartment;
    // SAFETY: In-process system ShellLink, no aggregation. All HSTRINGs live
    // through their calls. The private writable stream owns the serialized data.
    let stream = unsafe {
        let link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(shell_error)?;
        link.SetPath(&HSTRING::from(
            root.join("Launcher.exe")
                .to_str()
                .ok_or(Error::Conflict("non-Unicode path"))?,
        ))
        .map_err(shell_error)?;
        link.SetWorkingDirectory(&HSTRING::from(
            root.to_str().ok_or(Error::Conflict("non-Unicode path"))?,
        ))
        .map_err(shell_error)?;
        link.SetDescription(&HSTRING::from(description))
            .map_err(shell_error)?;
        let stream = SHCreateMemStream(None)
            .ok_or_else(|| Error::System("cannot allocate shell link".into()))?;
        let persistence: IPersistStream = link.cast().map_err(shell_error)?;
        persistence.Save(&stream, true).map_err(shell_error)?;
        stream
    };
    let mut size = 0;
    // SAFETY: The stream is private and seekable. Query a writable length and rewind.
    unsafe {
        stream
            .Seek(0, STREAM_SEEK_END, Some(&mut size))
            .map_err(shell_error)?;
        stream.Seek(0, STREAM_SEEK_SET, None).map_err(shell_error)?;
    }
    if !(1..=MAX_LINK).contains(&size) {
        return Err(Error::System("invalid shell link size".into()));
    }
    let mut bytes = vec![0; size as usize];
    let mut count = 0;
    // SAFETY: The initialized byte buffer has the checked stream length and
    // the count is a separate writable u32. The stream retains neither pointer.
    unsafe {
        stream
            .Read(bytes.as_mut_ptr().cast(), size as u32, Some(&mut count))
            .ok()
    }
    .map_err(shell_error)?;
    if u64::from(count) != size {
        return Err(Error::System("short shell link read".into()));
    }
    Ok(bytes)
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) enum Location {
    Start,
    Desktop,
}
impl Location {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Start => "OxiviewStartMenu",
            Self::Desktop => "OxiviewDesktop",
        }
    }
    fn enabled(self, manifest: Option<&Manifest>) -> bool {
        manifest.is_some_and(|m| match self {
            Self::Start => m.start_menu,
            Self::Desktop => m.desktop_shortcut,
        })
    }
    fn path(self, m: &Manifest) -> Result<PathBuf, Error> {
        use crate::Scope;
        let parent = known(match (Scope::of(m)?, self) {
            (Scope::User, Self::Start) => &FOLDERID_Programs,
            (Scope::User, Self::Desktop) => &FOLDERID_Desktop,
            (Scope::Machine, Self::Start) => &FOLDERID_CommonPrograms,
            (Scope::Machine, Self::Desktop) => &FOLDERID_PublicDesktop,
        })?;
        super::native::check_directory(&parent)?;
        Ok(parent.join(format!("{} ({}).lnk", m.id, m.channel)))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    pub(super) location: Location,
    before: Option<Vec<u8>>,
    after: Option<Vec<u8>>,
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, Error> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
        Ok(info)
            if info.is_file()
                && info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
                && info.len() <= MAX_LINK =>
        {
            Ok(Some(fs::read(path)?))
        }
        Ok(_) => Err(Error::Conflict("unsafe or oversized shortcut")),
    }
}

impl Change {
    pub(super) fn prepare(
        location: Location,
        root: &Path,
        key: &registry::Registration,
        identity: &Manifest,
        old: Option<&Manifest>,
        new: Option<&Manifest>,
    ) -> Result<Option<Self>, Error> {
        if !location.enabled(old) && !location.enabled(new) {
            return Ok(None);
        }
        let path = location.path(identity)?;
        let before = read(&path)?;
        if let Some(bytes) = before.as_deref() {
            let owned = location.enabled(old)
                && registry::read(key, location.key())? == Some(sha256(bytes)?);
            if !owned {
                if !location.enabled(new) {
                    return Ok(None);
                }
                return Err(Error::Conflict("shortcut is not owned or has been edited"));
            }
        }
        let after = if location.enabled(new) {
            match &before {
                Some(existing) => Some(existing.clone()),
                None => Some(render(root, &identity.name)?),
            }
        } else {
            None
        };
        Ok(Some(Self {
            location,
            before,
            after,
        }))
    }

    pub(super) fn digest(&self) -> Result<Option<String>, Error> {
        self.after
            .as_deref()
            .map(sha256)
            .transpose()
            .map_err(Into::into)
    }

    pub(super) fn apply(&self, m: &Manifest, reverse: bool) -> Result<(), Error> {
        let (from, to) = if reverse {
            (&self.after, &self.before)
        } else {
            (&self.before, &self.after)
        };
        if from == to {
            return Ok(());
        }
        let path = self.location.path(m)?;
        let parent = path
            .parent()
            .ok_or(Error::Conflict("missing shortcut directory"))?;
        if to.is_none() && !parent.try_exists()? {
            return Ok(());
        }
        let _parent = crate::disk::ensure(parent)?;
        let current = read(&path)?;
        if current == *to {
            return Ok(());
        }
        if current != *from {
            return Err(Error::NeedsRepair("shortcut changed during installation"));
        }
        if let Some(bytes) = to {
            if bytes.is_empty() || bytes.len() as u64 > MAX_LINK {
                return Err(Error::NeedsRepair("invalid shortcut receipt"));
            }
            let mut file = fs::File::create_new(path)?;
            file.write_all(bytes)?;
            file.sync_all()?;
        } else {
            fs::remove_file(path)?;
        }
        Ok(())
    }
}
