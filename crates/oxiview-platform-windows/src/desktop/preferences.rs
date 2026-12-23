//! Per-user preferences are sampled on the owner thread before first resize
//! and whenever Windows broadcasts a preference, color or theme change.

use oxiview_base::Color;
use oxiview_platform::{SystemAppearance, SystemPreferences};
use std::{mem::size_of, ptr};
use windows_sys::Win32::{
    Foundation::{ERROR_SUCCESS, HWND},
    Graphics::Dwm::{
        DWMWA_USE_IMMERSIVE_DARK_MODE, DwmGetColorizationColor, DwmSetWindowAttribute,
    },
    System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
    UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SystemParametersInfoW,
        },
    },
};

pub(super) fn sample() -> SystemPreferences {
    let appearance = dword(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
    )
    .map(|light| {
        if light == 0 {
            SystemAppearance::Dark
        } else {
            SystemAppearance::Light
        }
    });
    let text_scale = dword(r"Software\Microsoft\Accessibility", "TextScaleFactor")
        .filter(|percent| *percent > 0)
        .map(|percent| f64::from(percent) / 100.0);
    SystemPreferences {
        appearance,
        text_scale,
        accent_color: accent(),
        increased_contrast: contrast(),
        reduced_motion: reduced_motion(),
    }
}

pub(super) fn update_title(hwnd: HWND, preferences: SystemPreferences) {
    let dark = i32::from(
        preferences.appearance == Some(SystemAppearance::Dark)
            && preferences.increased_contrast != Some(true),
    );
    // SAFETY: The caller owns this HWND on the current thread. DWM reads the
    // four-byte BOOL synchronously. Older Windows builds can reject the attribute.
    let status = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            ptr::from_ref(&dark).cast(),
            size_of::<i32>() as u32,
        )
    };
    if status < 0 {
        tracing::debug!(status, "native immersive title bar unavailable");
    }
}

fn dword(path: &str, key: &str) -> Option<u32> {
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let path = wide(path);
    let key = wide(key);
    let mut value = 0_u32;
    let mut bytes = size_of::<u32>() as u32;
    // SAFETY: Both strings are terminated and the output points to a DWORD.
    // RegGetValueW checks both the registry type and the advertised capacity.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            path.as_ptr(),
            key.as_ptr(),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            ptr::from_mut(&mut value).cast(),
            &mut bytes,
        )
    };
    (status == ERROR_SUCCESS && bytes == size_of::<u32>() as u32).then_some(value)
}

fn accent() -> Option<Color> {
    let mut argb = 0_u32;
    let mut opaque = 0;
    // SAFETY: Both DWM outputs are live 32-bit stack values.
    let result = unsafe { DwmGetColorizationColor(&mut argb, &mut opaque) };
    let [alpha, red, green, blue] = argb.to_be_bytes();
    (result >= 0)
        .then(|| Color::from_rgba8(red, green, blue, if opaque != 0 { 255 } else { alpha }))
}

fn contrast() -> Option<bool> {
    let mut data = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: The SPI action matches this writable HIGHCONTRASTW including cbSize.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            data.cbSize,
            ptr::from_mut(&mut data).cast(),
            0,
        )
    };
    (ok != 0).then_some(data.dwFlags & HCF_HIGHCONTRASTON != 0)
}

fn reduced_motion() -> Option<bool> {
    let mut enabled = 0_i32;
    // SAFETY: This SPI action writes a BOOL, represented by a 32-bit integer.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            ptr::from_mut(&mut enabled).cast(),
            0,
        )
    };
    (ok != 0).then_some(enabled == 0)
}
