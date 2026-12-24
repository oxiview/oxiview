//! Machine installations share a private subtree whose owner and DACL
//! are checked before trusting its receipts. A foreign tree is never adopted.

use crate::{Error, disk};
use std::{io, os::windows::ffi::OsStrExt, path::Path, ptr};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, ERROR_SUCCESS, LocalFree},
        Security::{
            Authorization::*, DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION,
            PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
        },
        Storage::FileSystem::CreateDirectoryW,
    },
    core::w,
};

const SECURITY: u32 = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
struct Owned(PSECURITY_DESCRIPTOR);
impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: Every owned buffer came from a successful Windows LocalAlloc-backed call.
        unsafe {
            LocalFree(self.0);
        }
    }
}
fn required() -> Result<Owned, Error> {
    let mut sd = ptr::null_mut();
    // SAFETY: The terminated SDDL grants full control only to SYSTEM and
    // Administrators and propagates read/execute access for normal users.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)"),
            SDDL_REVISION_1,
            &mut sd,
            ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error().into());
    }
    Ok(Owned(sd))
}

fn canonical(sd: &Owned) -> Result<String, Error> {
    let mut text = ptr::null_mut();
    let mut len = 0;
    // SAFETY: sd holds an OS-allocated self-relative security descriptor.
    // The output is allocated by Windows and retained while copying UTF-16.
    if unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd.0,
            SDDL_REVISION_1,
            SECURITY,
            &mut text,
            &mut len,
        )
    } == 0
    {
        return Err(io::Error::last_os_error().into());
    }
    let _text = Owned(text.cast());
    if text.is_null() || len == 0 {
        return Err(Error::Conflict("missing machine security descriptor"));
    }
    // SAFETY: The successful call returned the allocated character count in len.
    let units = unsafe { std::slice::from_raw_parts(text, len as usize) };
    Ok(String::from_utf16_lossy(units)
        .trim_end_matches('\0')
        .replace("D:PAI", "D:P"))
}

pub(crate) fn ensure_protected(root: &Path, create: bool) -> Result<(), Error> {
    let base = root.parent().and_then(Path::parent).ok_or(Error::Usage)?;
    let _parent = disk::protect(base.parent().ok_or(Error::Usage)?)?;
    let path: Vec<_> = base.as_os_str().encode_wide().chain([0]).collect();
    let required = required()?;
    if create {
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: required.0,
            bInheritHandle: 0,
        };
        // SAFETY: The known folder path is terminated and the descriptor
        // belongs to this scope. Existing directories are verified below.
        if unsafe { CreateDirectoryW(path.as_ptr(), &attributes) } == 0 {
            let err = io::Error::last_os_error();
            if err.raw_os_error() != Some(ERROR_ALREADY_EXISTS as i32) {
                return Err(err.into());
            }
        }
    }
    let _lease = disk::protect(base)?;
    let mut owner = ptr::null_mut();
    let mut acl = ptr::null_mut();
    let mut actual = ptr::null_mut();
    // SAFETY: All outputs match the requested owner and DACL. Only the
    // descriptor owns memory. Its component pointers are never dereferenced.
    let status = unsafe {
        GetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            SECURITY,
            &mut owner,
            ptr::null_mut(),
            &mut acl,
            ptr::null_mut(),
            &mut actual,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32).into());
    }
    let current = Owned(actual);
    if current.0.is_null()
        || acl.is_null()
        || owner.is_null()
        || canonical(&current)? != canonical(&required)?
    {
        return Err(Error::Conflict(
            "unsafe machine installation owner or permissions",
        ));
    }
    Ok(())
}
