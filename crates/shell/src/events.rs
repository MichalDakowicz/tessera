//! Explorer, display, DPI and app-bar notifications on the shell's UI thread.

use super::*;
use std::cell::Cell;

const WM_BAR_REFRESH: u32 = WM_APP + 4;

thread_local! {
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    static READY: Cell<bool> = const { Cell::new(false) };
    static REFRESHING: Cell<bool> = const { Cell::new(false) };
    static PENDING: Cell<Option<Refresh>> = const { Cell::new(None) };
    static WORK_AREA: Cell<Option<(RECT, RECT)>> = const { Cell::new(None) };
}

#[derive(Clone, Copy, PartialEq)]
enum Refresh {
    Startup,
    Explorer,
    Geometry,
    WorkArea,
    Position,
    Dpi(u32),
}

/// Called once on the UI thread before the bar's window is created.
pub(crate) unsafe fn register_messages() {
    TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
    SHELLHOOK.store(RegisterWindowMessageW(w!("SHELLHOOK")), Ordering::Relaxed);
}

/// Called on the live bar after reading its initial config.
pub(crate) unsafe fn start(hwnd: HWND) {
    READY.set(true);
    refresh_bar(hwnd, Refresh::Startup);
}

/// Called while destroying the live bar. Ignore callbacks from removing the registration.
pub(crate) unsafe fn stop(hwnd: HWND) {
    READY.set(false);
    let _ = DeregisterShellHookWindow(hwnd);
    appbar::unregister(hwnd);
}

/// Called on the live bar once the new configuration is in STATE.
pub(crate) unsafe fn redock(hwnd: HWND) {
    refresh_bar(hwnd, Refresh::Geometry);
}

/// Route only the system messages that affect the live bar's placement or registration.
/// All calls that can dispatch messages run outside STATE borrows.
pub(crate) unsafe fn handle_message(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    let reason = match msg {
        m if m != 0 && m == TASKBAR_CREATED.get() => Refresh::Explorer,
        WM_DISPLAYCHANGE => Refresh::Geometry,
        WM_SETTINGCHANGE if wparam.0 == SPI_SETWORKAREA.0 as usize => Refresh::WorkArea,
        WM_DPICHANGED => Refresh::Dpi((wparam.0 & 0xFFFF) as u32),
        WM_BAR_REFRESH => {
            if !REFRESHING.get() {
                if let Some(reason) = PENDING.take() {
                    refresh_bar(hwnd, reason);
                }
            }
            return true;
        }
        WM_APPBAR if wparam.0 as u32 == ABN_POSCHANGED => Refresh::Position,
        WM_APPBAR if wparam.0 as u32 == ABN_FULLSCREENAPP => {
            if READY.get() {
                fullscreen(hwnd, lparam.0 != 0);
            }
            Refresh::Position
        }
        _ => return false,
    };
    refresh_bar(hwnd, reason);
    true
}

fn work_area_changed(previous: Option<(RECT, RECT)>, current: Option<(RECT, RECT)>) -> bool {
    current.is_some() && current != previous
}

/// Refresh the live bar on the UI thread. Suppress synchronous position callbacks while
/// negotiating and ignore queued work-area notifications that describe the result we just saw.
unsafe fn refresh_bar(hwnd: HWND, reason: Refresh) {
    if !READY.get() {
        return;
    }
    if REFRESHING.get() {
        // Read live geometry and DPI after the move finishes. Keep a pending Explorer
        // registration even if another display or DPI message arrives in the meantime.
        match reason {
            Refresh::Explorer => PENDING.set(Some(Refresh::Explorer)),
            Refresh::Geometry | Refresh::Dpi(_) if PENDING.get().is_none() => PENDING.set(Some(Refresh::Geometry)),
            _ => {}
        }
        return;
    }
    let monitor = appbar::monitor(hwnd);
    if reason == Refresh::WorkArea && !work_area_changed(WORK_AREA.get(), monitor.map(|m| (m.rcMonitor, m.rcWork))) {
        return;
    }

    REFRESHING.set(true);
    let registering = matches!(reason, Refresh::Startup | Refresh::Explorer);
    if registering {
        appbar::register(hwnd);
    }
    let dpi = match reason {
        Refresh::Dpi(dpi) => dpi,
        _ => GetDpiForWindow(hwnd),
    };
    let dpi_changed = dpi != 0 && STATE.with(|s| s.borrow().dpi != dpi);
    if dpi_changed {
        close_transients(); // The Start edit control still uses the old font.
        set_dpi(dpi);
        surface::release(surface::Slot::Bar);
    }
    if let Some(m) = monitor {
        if appbar::dock(hwnd, m.rcMonitor, reason != Refresh::Position || dpi_changed) {
            close_transients(); // Their positions are anchored to the old bar rect.
        }
    }
    WORK_AREA.set(appbar::monitor(hwnd).map(|m| (m.rcMonitor, m.rcWork)));

    if registering {
        if reason == Refresh::Explorer {
            let _ = DeregisterShellHookWindow(hwnd);
        }
        let _ = RegisterShellHookWindow(hwnd);
        let active = GetForegroundWindow();
        STATE.with(|s| s.borrow_mut().active = active);
        rescan(hwnd);
    }
    let rebuild = STATE.with(|s| {
        let s = s.borrow();
        (dpi_changed || (reason == Refresh::Explorer && s.cfg.taskbar.sync_windows_pins)).then(|| s.cfg.clone())
    });
    if let Some(cfg) = rebuild {
        apply_config(hwnd, cfg, true);
    }
    let _ = InvalidateRect(Some(hwnd), None, false);
    REFRESHING.set(false);
    if PENDING.get().is_some() {
        let _ = PostMessageW(Some(hwnd), WM_BAR_REFRESH, WPARAM(0), LPARAM(0));
    }
}

/// Called on the bar's thread, without borrows held across window destruction.
unsafe fn close_transients() {
    popup::close();
    start::close();
}

/// Move the live bar below fullscreen windows or restore its usual topmost position.
unsafe fn fullscreen(hwnd: HWND, open: bool) {
    let order = if open { HWND_BOTTOM } else { HWND_TOPMOST };
    let _ = SetWindowPos(hwnd, Some(order), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
    if open {
        let _ = EndMenu();
        close_transients();
    }
}

fn font_height(dpi: u32) -> i32 {
    -(9 * dpi as i32 / 72)
}

/// Called before the first config is applied, while the bar is still starting up.
pub(crate) unsafe fn init_dpi(hwnd: HWND) {
    let dpi = GetDpiForWindow(hwnd);
    set_dpi(if dpi == 0 { 96 } else { dpi });
}

/// Called on the UI thread with no edit control or paint still using the old fonts.
unsafe fn set_dpi(dpi: u32) {
    let make_font = |quality| {
        CreateFontW(
            font_height(dpi),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            quality,
            0,
            w!("Segoe UI"),
        )
    };
    let font = make_font(CLEARTYPE_QUALITY);
    let font_aa = make_font(FONT_QUALITY(CLEARTYPE_NATURAL_QUALITY as u8));
    free_fonts();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.dpi = dpi;
        s.font = font;
        s.font_aa = font_aa;
        s.img_px = 0; // Refresh both icon and logo images even if one size rounds to the old px.
    });
}

/// Release the fonts owned by STATE after their last use, on the UI thread.
pub(crate) unsafe fn free_fonts() {
    let fonts = STATE.with(|s| {
        let mut s = s.borrow_mut();
        [std::mem::take(&mut s.font), std::mem::take(&mut s.font_aa)]
    });
    for font in fonts {
        if !font.is_invalid() {
            let _ = DeleteObject(font.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_font_scales_with_dpi() {
        assert_eq!([72, 96, 120, 144, 192].map(font_height), [-9, -12, -15, -18, -24]);
    }

    #[test]
    fn ignores_the_work_area_already_observed_after_docking() {
        let bounds = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let area = Some((bounds, RECT { bottom: 1032, ..bounds }));
        assert!(!work_area_changed(area, area));
        assert!(!work_area_changed(area, None));
        assert!(work_area_changed(None, area));
        assert!(work_area_changed(area, Some((bounds, bounds))));
    }
}
