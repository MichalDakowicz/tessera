//! Fit the settings window's outer rectangle to the primary work area.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::c_void;
use std::mem::size_of;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForMonitor, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongW, SetWindowPos, GWL_EXSTYLE, GWL_STYLE, SWP_NOACTIVATE, SWP_NOZORDER, WINDOW_EX_STYLE, WINDOW_STYLE,
};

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

fn frame_insets(frame: RECT) -> [i32; 4] {
    [-frame.left, -frame.top, frame.right, frame.bottom]
}

pub(crate) fn enable_dpi_awareness() {
    // SAFETY: The documented awareness context is valid; failure is harmless.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

pub(crate) fn place(cc: &eframe::CreationContext<'_>, desired: [f32; 2]) {
    let Ok(handle) = cc.window_handle() else { return };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else { return };
    let hwnd = HWND(handle.hwnd.get() as *mut c_void);
    // SAFETY: The creation context owns a live HWND. The monitor and output pointers are valid;
    // SetWindowPos uses physical coordinates and does not change z-order or activation.
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        if monitor.0.is_null() {
            return;
        }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return;
        }
        let (mut dpi, mut dpi_y) = (0, 0);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y).is_err() || dpi == 0 {
            return;
        }
        let mut frame = RECT::default();
        let style = WINDOW_STYLE(GetWindowLongW(hwnd, GWL_STYLE) as u32);
        let ex_style = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
        if AdjustWindowRectExForDpi(&mut frame, style, false, ex_style, dpi).is_err() {
            return;
        }
        let work = RectPx {
            left: info.rcWork.left,
            top: info.rcWork.top,
            right: info.rcWork.right,
            bottom: info.rcWork.bottom,
        };
        let (x, y, width, height) = fit_window(work, dpi as f32 / 96.0, desired, frame_insets(frame));
        // The first move can trigger winit's DPI resize; repeat after that transition.
        for _ in 0..2 {
            let _ = SetWindowPos(hwnd, None, x, y, width, height, SWP_NOACTIVATE | SWP_NOZORDER);
        }
    }
}

#[cfg(test)]
#[path = "window_tests.rs"]
mod tests;
