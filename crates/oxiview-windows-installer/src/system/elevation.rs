//! A fixed operation crosses UAC. Pin the executable and its parents during
//! Authenticode verification and child launch. No command interpreter is used.

use crate::{Error, disk};
use std::{
    fs::OpenOptions,
    io,
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    ptr,
};
use windows_sys::{
    Wdk::System::SystemServices::RtlGetVersion,
    Win32::{
        Foundation::{CloseHandle, ERROR_CANCELLED, HANDLE, WAIT_OBJECT_0},
        Security::{
            GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation, WinTrust::*,
        },
        Storage::FileSystem::{FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ},
        System::{SystemInformation::OSVERSIONINFOW, Threading::*},
        UI::Shell::{
            SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
            ShellExecuteExW,
        },
    },
    core::w,
};

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: This guard owns exactly one successfully acquired token or child handle.
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub(crate) fn check_build(minimum: u32) -> Result<(), Error> {
    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: RtlGetVersion accepts this sized, writable OSVERSIONINFOW.
    if unsafe { RtlGetVersion(&mut version) } != 0
        || version.dwBuildNumber < minimum
        || !cfg!(target_arch = "x86_64")
    {
        return Err(Error::System(format!(
            "Windows x64 build {minimum} or later is required"
        )));
    }
    Ok(())
}

pub(crate) fn admin() -> Result<bool, Error> {
    let mut handle = ptr::null_mut();
    // SAFETY: Request only TOKEN_QUERY on the current process, returning a new owned handle.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut handle) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    let token = Handle(handle);
    let mut info = TOKEN_ELEVATION::default();
    let mut len = 0;
    // SAFETY: The information class matches the output layout. The token stays open through the query.
    if unsafe {
        GetTokenInformation(
            token.0,
            TokenElevation,
            (&raw mut info).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
    } == 0
    {
        return Err(io::Error::last_os_error().into());
    }
    Ok(info.TokenIsElevated != 0)
}

pub(crate) fn require_admin() -> Result<(), Error> {
    if admin()? {
        Ok(())
    } else {
        Err(Error::Conflict(
            "machine deployment requires an elevated administrator",
        ))
    }
}

fn authentic(file: &std::fs::File, path: &[u16]) -> Result<(), Error> {
    let mut identity = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: path.as_ptr(),
        hFile: file.as_raw_handle(),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 {
            pFile: &mut identity,
        },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL
            | WTD_DISABLE_MD2_MD4
            | WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT,
        ..Default::default()
    };
    let mut policy = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: The union tag identifies the file record and all borrowed
    // storage survives verification and the paired state-close call.
    let status = unsafe {
        let status = WinVerifyTrust(ptr::null_mut(), &mut policy, (&raw mut data).cast());
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(ptr::null_mut(), &mut policy, (&raw mut data).cast());
        status
    };
    if status != 0 {
        return Err(Error::System(format!(
            "trusted Authenticode signature required for elevation ({status:#x})"
        )));
    }
    Ok(())
}

pub(crate) fn elevate(arguments: &str) -> Result<(), Error> {
    use windows::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
    };
    let path = std::env::current_exe()?;
    let parent = path.parent().ok_or(Error::Usage)?;
    let _lease = disk::protect(parent)?;
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(&path)?;
    disk::inspect(&path)?;
    let executable: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    authentic(&file, &executable)?;
    let params: Vec<_> = arguments.encode_utf16().chain([0]).collect();
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("runas"),
        lpFile: executable.as_ptr(),
        lpParameters: params.as_ptr(),
        nShow: 0,
        ..Default::default()
    };
    // SAFETY: This executes on a worker and balances every successful STA initialization.
    // Literal runas and two terminated buffers stay alive through synchronous shell dispatch.
    let launched = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
            .ok()
            .map_err(|e| Error::System(e.to_string()))?;
        let ok = ShellExecuteExW(&mut info);
        let error = io::Error::last_os_error();
        CoUninitialize();
        if ok == 0 { Err(error) } else { Ok(()) }
    };
    if let Err(error) = launched {
        return if error.raw_os_error() == Some(ERROR_CANCELLED as i32) {
            Err(Error::Cancelled)
        } else {
            Err(error.into())
        };
    }
    if info.hProcess.is_null() {
        return Err(Error::System("missing elevated child handle".into()));
    }
    let child = Handle(info.hProcess);
    // Permit the elevated maintenance child to retire the original file.
    drop(file);
    drop(_lease);
    let mut code = 0;
    // SAFETY: NOCLOSEPROCESS transferred a live process handle and code is writable.
    unsafe {
        if WaitForSingleObject(child.0, INFINITE) != WAIT_OBJECT_0
            || GetExitCodeProcess(child.0, &mut code) == 0
        {
            return Err(io::Error::last_os_error().into());
        }
    }
    match code {
        0 => Ok(()),
        2 => Err(Error::Cancelled),
        _ => Err(Error::System(format!(
            "elevated installer exited with code {code}"
        ))),
    }
}
