//! A top-down DIB is retained for exposure damage until replaced or closed.

use super::Bitmap;
use crate::pump;
use oxiview_base::{NativeSurfaceHandle, NativeSurfaceKind, NativeSurfaceLease, RgbaImage};
use oxiview_platform::Error;
use std::{ptr::with_exposed_provenance_mut, rc::Rc};
use windows_sys::Win32::{Foundation::HWND, Graphics::Gdi::*};

/// Exclusive GDI presentation target for the Windows CPU renderer.
pub struct CpuSurface {
    lease: NativeSurfaceLease,
    scratch: Bitmap,
}

impl CpuSurface {
    /// Acquires a fresh Win32 presentation target on the window thread.
    ///
    /// # Errors
    /// Returns an error if the handle is closed, incompatible or already leased.
    pub fn new(handle: &NativeSurfaceHandle) -> Result<Self, Error> {
        if !matches!(handle.kind(), NativeSurfaceKind::Win32Hwnd { .. }) {
            return Err(Error::OperationFailed("expected a Win32 surface".into()));
        }
        let lease = handle
            .try_acquire()
            .ok_or_else(|| Error::OperationFailed("CPU surface unavailable".into()))?;
        Ok(Self {
            lease,
            scratch: Bitmap::default(),
        })
    }

    /// Submits a full straight sRGB RGBA8 image at physical size on the window thread.
    /// Returns false when the target has closed or has no drawable area.
    ///
    /// # Errors
    /// Reports failure to obtain or draw into the native device context.
    pub fn present(&mut self, image: &RgbaImage) -> Result<bool, Error> {
        if !self.scratch.update(image) {
            return Ok(false);
        }
        let bitmap = std::mem::take(&mut self.scratch);
        let address = self.lease.handle().address();
        let result = self
            .lease
            .on_owner_thread(move || submit(with_exposed_provenance_mut(address.get()), bitmap));
        let Some(previous) = result.transpose()?.flatten() else {
            return Ok(false);
        };
        self.scratch = previous;
        Ok(true)
    }
}

fn submit(hwnd: HWND, bitmap: Bitmap) -> Result<Option<Bitmap>, Error> {
    let Some(native) = pump::find(hwnd).filter(|win| !win.shared.closing()) else {
        return Ok(None);
    };
    let current = || -> Result<bool, Error> {
        let size = native.current_size()?;
        Ok(size.width == bitmap.width as u32 && size.height == bitmap.height as u32)
    };
    if !current()? {
        return Ok(None);
    }
    // SAFETY: The owner thread holds the leased HWND live across this call.
    let dc = unsafe { GetDC(hwnd) };
    if dc.is_null() {
        return Err(pump::last_error());
    }
    let success = draw(dc, &bitmap);
    // SAFETY: Pair the DC with its original HWND and thread.
    unsafe {
        ReleaseDC(hwnd, dc);
    }
    if !success && !current()? {
        return Ok(None);
    }
    if !success {
        return Err(Error::OperationFailed(
            "GDI bitmap submission failed".into(),
        ));
    }
    let previous = native.bitmap.replace(Some(Rc::new(bitmap)));
    Ok(Some(
        previous
            .and_then(|b| Rc::try_unwrap(b).ok())
            .unwrap_or_default(),
    ))
}

fn draw(dc: HDC, bitmap: &Bitmap) -> bool {
    let header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: bitmap.width,
            biHeight: -bitmap.height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let height = bitmap.height as u32;
    // SAFETY: The DC is live until the matching ReleaseDC or EndPaint.
    // The validated image has exactly width * height top-down DWORD pixels.
    unsafe {
        SetDIBitsToDevice(
            dc,
            0,
            0,
            bitmap.width as u32,
            height,
            0,
            0,
            0,
            height,
            bitmap.bytes.as_ptr().cast(),
            &header,
            DIB_RGB_COLORS,
        ) > 0
    }
}

pub(crate) fn paint(hwnd: HWND, bitmap: Option<Rc<Bitmap>>) -> bool {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: Called inside WM_PAINT on this window's thread with writable storage.
    let dc = unsafe { BeginPaint(hwnd, &mut ps) };
    let painted = !dc.is_null() && bitmap.is_some_and(|bitmap| draw(dc, &bitmap));
    // SAFETY: The PAINTSTRUCT belongs to the matching BeginPaint.
    unsafe {
        EndPaint(hwnd, &ps);
    }
    painted
}
