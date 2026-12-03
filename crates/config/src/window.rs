//! Initial window placement inside the primary monitor's work area.
//!
//! Queries Win32 for the primary monitor's work area (`rcWork`, which excludes
//! Explorer's taskbar and tessera's own app bar) and effective DPI, then maps
//! physical pixels to egui logical points so the settings window opens centred
//! and clear of the bar at any display scale.

use std::ffi::c_void;
use std::mem::size_of;

use windows::Win32::Foundation::{POINT, RECT};

/// Monitor work area in physical pixels (`rcWork` from Win32).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RectPx {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Centre a window of `desired_size_pt` inside `work_area_px` at display `scale`,
/// shrinking it to fit if the work area is smaller. Returns `(pos_pt, size_pt)`
/// in egui logical points.
pub(crate) fn fit_window(work_area_px: RectPx, scale: f32, desired_size_pt: [f32; 2]) -> ([f32; 2], [f32; 2]) {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };

    let work_left = work_area_px.left as f32 / scale;
    let work_top = work_area_px.top as f32 / scale;
    let work_w = (work_area_px.right - work_area_px.left).max(0) as f32 / scale;
    let work_h = (work_area_px.bottom - work_area_px.top).max(0) as f32 / scale;

    let width = desired_size_pt[0].max(0.0).min(work_w);
    let height = desired_size_pt[1].max(0.0).min(work_h);

    let x = work_left + (work_w - width) * 0.5;
    let y = work_top + (work_h - height) * 0.5;
    ([x, y], [width, height])
}

/// Primary monitor's work area in physical pixels and its display scale factor.
///
/// Enables Per-Monitor V2 DPI awareness first so Win32 returns physical pixels
/// and the real monitor DPI rather than 96-DPI virtualised coordinates.
pub(crate) fn primary_work_area() -> Option<(RectPx, f32)> {
    const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;
    const MONITOR_DEFAULTTOPRIMARY: u32 = 1;
    const MDT_EFFECTIVE_DPI: u32 = 0;

    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: RECT,
        rc_work: RECT,
        dw_flags: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn SetProcessDpiAwarenessContext(value: isize) -> i32;
        fn MonitorFromPoint(pt: POINT, dw_flags: u32) -> *mut c_void;
        fn GetMonitorInfoW(hmonitor: *mut c_void, lpmi: *mut MonitorInfo) -> i32;
        fn GetDpiForSystem() -> u32;
    }

    #[link(name = "shcore")]
    extern "system" {
        fn GetDpiForMonitor(hmonitor: *mut c_void, dpi_type: u32, dpi_x: *mut u32, dpi_y: *mut u32) -> i32;
    }

    // SAFETY: `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` (-4) is a Win32 pseudo-handle constant;
    // failing when awareness was already set is harmless and ignored.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    // SAFETY: `POINT { x: 0, y: 0 }` and `MONITOR_DEFAULTTOPRIMARY` are plain value arguments.
    let monitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    if monitor.is_null() {
        return None;
    }

    let mut info = MonitorInfo {
        cb_size: size_of::<MonitorInfo>() as u32,
        rc_monitor: RECT::default(),
        rc_work: RECT::default(),
        dw_flags: 0,
    };
    // SAFETY: `monitor` is a non-null HMONITOR from `MonitorFromPoint`; `info` is valid, writable
    // and its `cb_size` matches `size_of::<MonitorInfo>()`.
    let ok = unsafe { GetMonitorInfoW(monitor, &mut info) } != 0;
    if !ok {
        return None;
    }

    let mut dpi_x = 0u32;
    let mut dpi_y = 0u32;
    // SAFETY: `monitor` is a valid HMONITOR; `dpi_x` and `dpi_y` are valid writable out-pointers.
    let hr = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
    let dpi = if hr == 0 && dpi_x > 0 {
        dpi_x
    } else {
        // SAFETY: `GetDpiForSystem` takes no arguments and is safe to call from any thread.
        let sys = unsafe { GetDpiForSystem() };
        if sys > 0 {
            sys
        } else {
            96
        }
    };

    let r = info.rc_work;
    let rect = RectPx { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
    Some((rect, dpi as f32 / 96.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESIRED: [f32; 2] = [820.0, 600.0];

    fn assert_near(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 1e-3, "expected {expected}, got {actual}");
    }

    fn assert_inside_work_area(work: RectPx, scale: f32, pos: [f32; 2], size: [f32; 2]) {
        let left = work.left as f32 / scale;
        let top = work.top as f32 / scale;
        let right = work.right as f32 / scale;
        let bottom = work.bottom as f32 / scale;
        assert!(pos[0] >= left - 1e-3, "left {} < {left}", pos[0]);
        assert!(pos[1] >= top - 1e-3, "top {} < {top}", pos[1]);
        assert!(pos[0] + size[0] <= right + 1e-3, "right {} > {right}", pos[0] + size[0]);
        assert!(pos[1] + size[1] <= bottom + 1e-3, "bottom {} > {bottom}", pos[1] + size[1]);
    }

    #[test]
    fn centres_at_100_125_150_and_shrinks_at_175_percent() {
        // 1920x1080 display with a 48 px bottom app bar -> work area height 1032 px.
        let work = RectPx { left: 0, top: 0, right: 1920, bottom: 1032 };

        // 100 %: 1920x1032 pt
        let (pos, size) = fit_window(work, 1.0, DESIRED);
        assert_eq!(size, DESIRED);
        assert_near(pos[0], 550.0);
        assert_near(pos[1], 216.0);
        assert_inside_work_area(work, 1.0, pos, size);

        // 125 %: 1536x825.6 pt
        let (pos, size) = fit_window(work, 1.25, DESIRED);
        assert_eq!(size, DESIRED);
        assert_near(pos[0], 358.0);
        assert_near(pos[1], 112.8);
        assert_inside_work_area(work, 1.25, pos, size);

        // 150 %: 1280x688 pt
        let (pos, size) = fit_window(work, 1.5, DESIRED);
        assert_eq!(size, DESIRED);
        assert_near(pos[0], 230.0);
        assert_near(pos[1], 44.0);
        assert_inside_work_area(work, 1.5, pos, size);

        // 175 %: 1097.14x589.71 pt -> height shrinks to fit, y sits at top edge (0)
        let (pos, size) = fit_window(work, 1.75, DESIRED);
        assert_near(size[0], 820.0);
        assert_near(size[1], 1032.0 / 1.75);
        assert_near(pos[0], (1920.0 / 1.75 - 820.0) * 0.5);
        assert_near(pos[1], 0.0);
        assert_inside_work_area(work, 1.75, pos, size);
    }

    #[test]
    fn respects_bar_on_each_edge() {
        // 1920x1080 at 125 % (1536x864 pt) with a 60 px (48 pt) bar on each edge.
        let scale = 1.25;
        let cases = [
            // Bottom bar
            (RectPx { left: 0, top: 0, right: 1920, bottom: 1020 }, [358.0, 108.0]),
            // Top bar (work area offset down by 60 px = 48 pt)
            (RectPx { left: 0, top: 60, right: 1920, bottom: 1080 }, [358.0, 156.0]),
            // Left bar (work area offset right by 60 px = 48 pt)
            (RectPx { left: 60, top: 0, right: 1920, bottom: 1080 }, [382.0, 132.0]),
            // Right bar
            (RectPx { left: 0, top: 0, right: 1860, bottom: 1080 }, [334.0, 132.0]),
        ];

        for (work, expected_pos) in cases {
            let (pos, size) = fit_window(work, scale, DESIRED);
            assert_eq!(size, DESIRED);
            assert_near(pos[0], expected_pos[0]);
            assert_near(pos[1], expected_pos[1]);
            assert_inside_work_area(work, scale, pos, size);
        }
    }

    #[test]
    fn shrinks_both_axes_and_keeps_top_left_offset_when_work_area_is_smaller() {
        // 800x500 px work area offset by (60, 48) px at 125 % -> 640x400 pt at (48.0, 38.4).
        let work = RectPx { left: 60, top: 48, right: 860, bottom: 548 };
        let (pos, size) = fit_window(work, 1.25, DESIRED);
        assert_near(size[0], 640.0);
        assert_near(size[1], 400.0);
        assert_near(pos[0], 48.0);
        assert_near(pos[1], 38.4);
        assert_inside_work_area(work, 1.25, pos, size);
    }

    #[test]
    fn invalid_scale_falls_back_to_unity() {
        let work = RectPx { left: 0, top: 0, right: 1920, bottom: 1032 };
        assert_eq!(fit_window(work, 0.0, DESIRED), fit_window(work, 1.0, DESIRED));
        assert_eq!(fit_window(work, -1.25, DESIRED), fit_window(work, 1.0, DESIRED));
        assert_eq!(fit_window(work, f32::NAN, DESIRED), fit_window(work, 1.0, DESIRED));
    }
}
