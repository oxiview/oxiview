//! Synchronous HTTPS on a maintenance worker with Windows certificate checks.
//! The server cannot redirect the request or negotiate ambient credentials.

use crate::{Error, disk};
use std::{
    ffi::c_void,
    fs::{File, OpenOptions},
    io::{self, Seek, Write},
    os::windows::fs::OpenOptionsExt,
    path::Path,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Networking::WinHttp::*,
        Storage::FileSystem::{FILE_FLAG_DELETE_ON_CLOSE, FILE_FLAG_OPEN_REPARSE_POINT},
    },
    core::w,
};

const LIMIT: u64 = oxiview_installer_core::MAX_PAYLOAD_BYTES + 256 * 1024 * 1024;

struct Handle(*mut c_void);
impl Handle {
    fn checked(handle: *mut c_void) -> io::Result<Self> {
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(handle))
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: Each non-null WinHTTP handle has a single owner, closed
        // after all synchronous calls and its child handles have returned.
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn check(result: i32) -> io::Result<()> {
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(super) fn download(root: &Path, host: &str, path: &str) -> Result<File, Error> {
    let dir = root.join("staging");
    let _lease = disk::protect(&dir)?;
    let destination = dir.join(format!(".download-{}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .read(true)
        .share_mode(0)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(destination)?;
    let host: Vec<_> = host.encode_utf16().chain([0]).collect();
    let path: Vec<_> = format!("/{path}").encode_utf16().chain([0]).collect();
    let start = Instant::now();
    // SAFETY: Constant terminated user agent, default proxy and synchronous mode.
    let session = Handle::checked(unsafe {
        WinHttpOpen(
            w!("oxiview-maintenance/1"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        )
    })?;
    // SAFETY: The session stays open throughout this call and all derived requests.
    check(unsafe { WinHttpSetTimeouts(session.0, 10_000, 15_000, 30_000, 30_000) })?;
    // SAFETY: Bounded, terminated host string and standard HTTPS port.
    let connection = Handle::checked(unsafe { WinHttpConnect(session.0, host.as_ptr(), 443, 0) })?;
    // SAFETY: A live connection and terminated GET path with no optional buffers.
    let request = Handle::checked(unsafe {
        WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        )
    })?;
    receive(&request)?;
    let mut bytes = 0;
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        if start.elapsed() > Duration::from_secs(600) {
            return Err(Error::System("update timeout".into()));
        }
        let mut read = 0;
        // SAFETY: The synchronous read is bounded by the allocated slice.
        // The output count lives through the call.
        check(unsafe {
            WinHttpReadData(
                request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut read,
            )
        })?;
        if read == 0 {
            break;
        }
        bytes += u64::from(read);
        if bytes > LIMIT {
            return Err(Error::Conflict("update exceeds size limit"));
        }
        file.write_all(&buffer[..read as usize])?;
    }
    file.rewind()?;
    Ok(file)
}

fn receive(request: &Handle) -> Result<(), Error> {
    let disabled =
        WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS;
    let mut status = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: Synchronous request with DWORD options and no body. The status
    // query is numeric with a DWORD-sized writable buffer and length output.
    unsafe {
        check(WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&raw const disabled).cast(),
            size,
        ))?;
        check(WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0))?;
        check(WinHttpReceiveResponse(request.0, null_mut()))?;
        check(WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut size,
            null_mut(),
        ))?;
    }
    if status != 200 {
        return Err(Error::System(format!("update HTTP status {status}")));
    }
    Ok(())
}
