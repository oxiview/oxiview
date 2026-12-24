//! Only known REG_SZ values under the scope-specific uninstall
//! key are managed. Preserve externally edited values and unrelated subkeys.

use crate::Error;
use std::{io, ptr};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::*,
};

pub(super) struct Registration {
    pub(super) scope: crate::Scope,
    pub(super) key: String,
}

impl Registration {
    fn hive(&self) -> HKEY {
        match self.scope {
            crate::Scope::User => HKEY_CURRENT_USER,
            crate::Scope::Machine => HKEY_LOCAL_MACHINE,
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn status(code: u32) -> Result<(), Error> {
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(Error::System(format!(
            "uninstall registry: {}",
            io::Error::from_raw_os_error(code as i32)
        )))
    }
}

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: This private guard owns one key returned by RegOpenKeyExW.
        unsafe {
            RegCloseKey(self.0);
        }
    }
}

fn open(path: &Registration) -> Result<Option<Key>, Error> {
    let mut key = ptr::null_mut();
    // SAFETY: The terminated path and output handle remain live for this call.
    let code =
        unsafe { RegOpenKeyExW(path.hive(), wide(&path.key).as_ptr(), 0, KEY_READ, &mut key) };
    if code == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    status(code)?;
    Ok(Some(Key(key)))
}

pub(super) fn exists(path: &Registration) -> Result<bool, Error> {
    Ok(open(path)?.is_some())
}

pub(super) fn read(path: &Registration, name: &str) -> Result<Option<String>, Error> {
    let mut buffer = vec![0u16; 32768];
    let mut bytes = std::mem::size_of_val(buffer.as_slice()) as u32;
    // SAFETY: Both input names are terminated, the output is aligned and
    // the API is given the exact byte capacity and only accepts strings.
    let code = unsafe {
        RegGetValueW(
            path.hive(),
            wide(&path.key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if code == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    status(code)?;
    let data = buffer
        .get(..bytes as usize / 2)
        .and_then(|s| s.strip_suffix(&[0]))
        .ok_or_else(|| Error::System("invalid uninstall value".into()))?;
    String::from_utf16(data)
        .map(Some)
        .map_err(|_| Error::System("invalid UTF-16 in uninstall value".into()))
}

pub(super) fn write(path: &Registration, name: &str, value: Option<&str>) -> Result<(), Error> {
    let key = wide(&path.key);
    let name = wide(name);
    let code = if let Some(value) = value {
        let data = wide(value);
        // SAFETY: Inputs are owned, terminated UTF-16, and the byte count
        // includes the string terminator. RegSetKeyValueW copies synchronously.
        unsafe {
            RegSetKeyValueW(
                path.hive(),
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                std::mem::size_of_val(data.as_slice()) as u32,
            )
        }
    } else {
        // SAFETY: Delete only this exact named value, never a subtree.
        unsafe { RegDeleteKeyValueW(path.hive(), key.as_ptr(), name.as_ptr()) }
    };
    if code == ERROR_FILE_NOT_FOUND && value.is_none() {
        return Ok(());
    }
    status(code)
}

pub(super) fn prune(path: &Registration) -> Result<(), Error> {
    let Some(key) = open(path)? else {
        return Ok(());
    };
    let (mut children, mut values) = (0, 0);
    // SAFETY: Query only two scalar counts from a live key. All unused
    // optional outputs are null and the two writable counts do not alias.
    status(unsafe {
        RegQueryInfoKeyW(
            key.0,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null(),
            &mut children,
            ptr::null_mut(),
            ptr::null_mut(),
            &mut values,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
        )
    })?;
    if children == 0 && values == 0 {
        drop(key);
        // SAFETY: The terminated per-product key was observed empty. This
        // nonrecursive operation also fails if a subkey appeared since then.
        status(unsafe { RegDeleteKeyW(path.hive(), wide(&path.key).as_ptr()) })?;
    }
    Ok(())
}
