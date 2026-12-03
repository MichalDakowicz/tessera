//! Fit the settings window's outer rectangle to the primary work area.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::c_void;
use std::mem::size_of;
use windows::Win32::Foundation::{POINT, RECT};

#[derive(Clone, Copy, Debug)]
struct RectPx {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

fn fit_window(work: RectPx, scale: f32, desired: [f32; 2], frame: [i32; 4]) -> (i32, i32, i32, i32) {
    let width = ((desired[0] * scale).round() as i32 + frame[0] + frame[2]).min(work.right - work.left).max(0);
    let height = ((desired[1] * scale).round() as i32 + frame[1] + frame[3]).min(work.bottom - work.top).max(0);
    (work.left + (work.right - work.left - width) / 2, work.top + (work.bottom - work.top - height) / 2, width, height)
}

#[repr(C)]
struct MonitorInfo {
    cb_size: u32,
    monitor: RECT,
    work: RECT,
    flags: u32,
}
#[link(name = "user32")]
extern "system" {
    fn SetProcessDpiAwarenessContext(value: isize) -> i32;
    fn MonitorFromPoint(pt: POINT, flags: u32) -> *mut c_void;
    fn GetMonitorInfoW(monitor: *mut c_void, info: *mut MonitorInfo) -> i32;
    fn GetWindowLongW(hwnd: *mut c_void, index: i32) -> i32;
    fn AdjustWindowRectExForDpi(rect: *mut RECT, style: u32, menu: i32, ex_style: u32, dpi: u32) -> i32;
    fn SetWindowPos(hwnd: *mut c_void, after: *mut c_void, x: i32, y: i32, width: i32, height: i32, flags: u32) -> i32;
}
#[link(name = "shcore")]
extern "system" {
    fn GetDpiForMonitor(monitor: *mut c_void, kind: u32, x: *mut u32, y: *mut u32) -> i32;
}

pub(crate) fn enable_dpi_awareness() {
    // SAFETY: -4 is the documented per-monitor-v2 pseudo-handle; failure is harmless.
    unsafe {
        SetProcessDpiAwarenessContext(-4);
    }
}

pub(crate) fn place(cc: &eframe::CreationContext<'_>, desired: [f32; 2]) {
    let Ok(handle) = cc.window_handle() else { return };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else { return };
    let hwnd = handle.hwnd.get() as *mut c_void;
    // SAFETY: The creation context owns a live HWND. The monitor and output pointers are valid;
    // SetWindowPos uses physical coordinates and does not change z-order or activation.
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, 1);
        if monitor.is_null() {
            return;
        }
        let mut info = MonitorInfo {
            cb_size: size_of::<MonitorInfo>() as u32,
            monitor: RECT::default(),
            work: RECT::default(),
            flags: 0,
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return;
        }
        let (mut dpi, mut dpi_y) = (0, 0);
        if GetDpiForMonitor(monitor, 0, &mut dpi, &mut dpi_y) != 0 || dpi == 0 {
            return;
        }
        let mut frame = RECT::default();
        let style = GetWindowLongW(hwnd, -16) as u32;
        let ex_style = GetWindowLongW(hwnd, -20) as u32;
        if AdjustWindowRectExForDpi(&mut frame, style, 0, ex_style, dpi) == 0 {
            return;
        }
        let work =
            RectPx { left: info.work.left, top: info.work.top, right: info.work.right, bottom: info.work.bottom };
        let (x, y, width, height) =
            fit_window(work, dpi as f32 / 96.0, desired, [-frame.left, -frame.top, frame.right, frame.bottom]);
        SetWindowPos(hwnd, std::ptr::null_mut(), x, y, width, height, 0x0014);
    }
}

#[cfg(test)]
#[path = "window_tests.rs"]
mod tests;
