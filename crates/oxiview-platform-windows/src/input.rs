//! Captures Win32 input on the HWND thread. Native calls can synchronously
//! reenter the window procedure, so they never borrow the input queue.

#[cfg(target_os = "windows")]
mod ime;
mod keys;
#[cfg(target_os = "windows")]
mod pointer;
mod state;
#[cfg(target_os = "windows")]
mod win;
#[cfg(target_os = "windows")]
pub(crate) use win::Input;

fn point(x: i32, y: i32, scale: f64) -> oxiview_base::Point {
    oxiview_base::Point::new(f64::from(x) / scale, f64::from(y) / scale)
}

fn coordinates(packed: isize) -> (i32, i32) {
    (i32::from(packed as i16), i32::from((packed >> 16) as i16))
}

fn wheel_distance(units: i16, step: f64) -> f64 {
    f64::from(units) * step / 120.0
}

#[cfg(test)]
mod tests;
