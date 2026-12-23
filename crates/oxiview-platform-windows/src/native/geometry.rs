//! Client geometry in physical pixels and a monitor-specific prediction clock.

use crate::pump::last_error;
use oxiview_platform::{Error, PhysicalSize, WindowAttributes};
use std::{ptr::null_mut, time::Duration};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::{
        Dwm::{DWM_TIMING_INFO, DwmGetCompositionTimingInfo},
        Gdi::*,
    },
    System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

pub(super) fn fit(hwnd: HWND, attributes: &WindowAttributes) -> Result<f64, Error> {
    // SAFETY: A newly created HWND on this DPI-aware thread.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        return Err(last_error());
    }
    let scale = f64::from(dpi) / 96.0;
    let size = attributes.logical_size;
    let width = (size.width() * scale).round();
    let height = (size.height() * scale).round();
    if ![width, height]
        .into_iter()
        .all(|v| (1.0..=f64::from(i32::MAX / 2)).contains(&v))
    {
        return Err(Error::InvalidWindowAttributes(
            "invalid physical size".into(),
        ));
    }
    let mut rect = RECT {
        right: width as i32,
        bottom: height as i32,
        ..Default::default()
    };
    // SAFETY: The style and DPI match this window and rect is writable.
    if unsafe { AdjustWindowRectExForDpi(&mut rect, WS_OVERLAPPEDWINDOW, 0, 0, dpi) } == 0 {
        return Err(last_error());
    }
    place(hwnd, rect, SWP_NOMOVE)?;
    Ok(scale)
}

fn place(hwnd: HWND, rect: RECT, flags: SET_WINDOW_POS_FLAGS) -> Result<(), Error> {
    // SAFETY: The window belongs to this thread. SWP_NOZORDER ignores the null insert-after handle.
    if unsafe {
        SetWindowPos(
            hwnd,
            null_mut(),
            rect.left,
            rect.top,
            rect.right.saturating_sub(rect.left),
            rect.bottom.saturating_sub(rect.top),
            flags | SWP_NOACTIVATE | SWP_NOZORDER,
        )
    } == 0
    {
        return Err(last_error());
    }
    Ok(())
}

pub(super) fn suggested(hwnd: HWND, l: isize) -> Result<(), Error> {
    if l == 0 {
        return Err(Error::OperationFailed("missing DPI rectangle".into()));
    }
    // SAFETY: WM_DPICHANGED supplies a RECT valid for this synchronous
    // callback. Copy it before SetWindowPos can reenter the procedure.
    let rect = unsafe { *(l as *const RECT) };
    place(hwnd, rect, 0)
}

pub(super) fn size(hwnd: HWND) -> Result<PhysicalSize, Error> {
    let mut rect = RECT::default();
    // SAFETY: Both queries use this live HWND and a stack-local rectangle.
    unsafe {
        if IsIconic(hwnd) != 0 {
            return Ok(PhysicalSize {
                width: 0,
                height: 0,
            });
        }
        if GetClientRect(hwnd, &mut rect) == 0 {
            return Err(last_error());
        }
    }
    Ok(PhysicalSize {
        width: rect.right.max(0) as u32,
        height: rect.bottom.max(0) as u32,
    })
}

fn monitor_rate(hwnd: HWND) -> Option<u32> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    // SAFETY: Both buffers carry their ABI size. On success szDevice contains
    // the terminated device name for the monitor containing most of the HWND.
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(monitor, &mut info.monitorInfo) == 0
            || EnumDisplaySettingsW(info.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) == 0
        {
            return None;
        }
    }
    (20..=1000)
        .contains(&mode.dmDisplayFrequency)
        .then_some(mode.dmDisplayFrequency)
}

pub(super) fn timing(hwnd: HWND, now: Duration) -> (Duration, Duration) {
    let rate = monitor_rate(hwnd).unwrap_or(60);
    let mut info = DWM_TIMING_INFO {
        cbSize: size_of::<DWM_TIMING_INFO>() as u32,
        ..Default::default()
    };
    let (mut counter, mut frequency) = (0, 0);
    // SAFETY: DWM requires a null HWND on supported Windows versions. The QPC
    // and timing buffers are writable and read by value only on success.
    let valid = unsafe {
        DwmGetCompositionTimingInfo(null_mut(), &mut info) >= 0
            && QueryPerformanceFrequency(&mut frequency) != 0
            && QueryPerformanceCounter(&mut counter) != 0
    };
    if valid && frequency > 0 && info.qpcRefreshPeriod > 0 {
        let hz = frequency as f64 / info.qpcRefreshPeriod as f64;
        if (hz - f64::from(rate)).abs() < 1.5 {
            let since = (counter as u64).saturating_sub(info.qpcVBlank) % info.qpcRefreshPeriod;
            return (
                Duration::from_secs_f64(1.0 / hz),
                now.saturating_sub(Duration::from_secs_f64(since as f64 / frequency as f64)),
            );
        }
    }
    // DWM timing is desktop-wide. Preserve the actual monitor cadence on mixed displays.
    (Duration::from_secs_f64(1.0 / f64::from(rate)), now)
}
