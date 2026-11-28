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

#[derive(Clone, Copy, Debug, PartialEq)]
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

/// Handle activation on the live bar from the shell hook.
pub(crate) unsafe fn window_activated(hwnd: HWND, active: HWND) {
    if READY.get() {
        // The popup and Start menu take the foreground; keep the app that had it.
        if !own_window(active) {
            STATE.with(|s| s.borrow_mut().set_active_window(active));
        }
        fullscreen::restore_if_fullscreen_ended(hwnd);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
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
                fullscreen::notify(hwnd, lparam.0 != 0);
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
        // Synchronous callbacks from our own negotiation land here; run them after the move.
        // Dock's approved-position dedupe keeps a queued Position from looping.
        PENDING.set(pend(PENDING.get(), reason));
        return;
    }
    let monitor = appbar::monitor();
    if reason == Refresh::WorkArea && !work_area_changed(WORK_AREA.get(), monitor.map(|m| (m.rcMonitor, m.rcWork))) {
        return;
    }

    REFRESHING.set(true);
    let registering = matches!(reason, Refresh::Startup | Refresh::Explorer);
    // False when already registered: a primary DPI change also broadcasts TaskbarCreated.
    let fresh = registering && appbar::register(hwnd);
    let dpi = match reason {
        Refresh::Dpi(dpi) => dpi,
        _ => GetDpiForWindow(hwnd),
    };
    let dpi_changed = dpi != 0 && STATE.with(|s| s.borrow().dpi != dpi);
    if dpi_changed {
        close_transients(); // The Start edit control still uses the old font.
        dpi::set(dpi);
        surface::release(surface::Slot::Bar);
    }
    let moved = monitor.is_some_and(|m| appbar::dock(hwnd, m.rcMonitor, reason != Refresh::Position || dpi_changed));
    // A display change can put the same bar rectangle on a different monitor.
    if moved || matches!(reason, Refresh::Geometry | Refresh::Explorer) {
        fullscreen::reconcile(hwnd, fresh && reason == Refresh::Explorer);
    }
    if moved {
        close_transients(); // Their positions are anchored to the old bar rect.
    }
    WORK_AREA.set(appbar::monitor().map(|m| (m.rcMonitor, m.rcWork)));

    if registering {
        if reason == Refresh::Explorer {
            let _ = DeregisterShellHookWindow(hwnd);
        }
        let _ = RegisterShellHookWindow(hwnd);
        let active = GetForegroundWindow();
        if !own_window(active) {
            STATE.with(|s| s.borrow_mut().set_active_window(active));
        }
        rescan(hwnd);
    }
    let rebuild = STATE.with(|s| {
        let s = s.borrow();
        (dpi_changed || (fresh && reason == Refresh::Explorer && s.cfg.taskbar.sync_windows_pins))
            .then(|| s.cfg.clone())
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

/// Called on the bar's thread, without borrows held across window destruction. The tip goes
/// through `pointer::hide_tip` so the next move over the same button asks for a new hover.
pub(crate) unsafe fn close_transients() {
    pointer::hide_tip();
    popup::close();
    start::close_for_geometry();
}

/// The refresh to run once the current one finishes, given a new `r` arriving meanwhile.
/// Live geometry and DPI are read when it runs, so DPI collapses into Geometry and a work-area
/// change into Position. A stronger refresh is never replaced: Explorer re-registers and
/// redocks, Geometry redocks with force, Position redocks only if the request changed.
fn pend(cur: Option<Refresh>, r: Refresh) -> Option<Refresh> {
    let r = match r {
        Refresh::Startup | Refresh::Explorer => Refresh::Explorer,
        Refresh::Geometry | Refresh::Dpi(_) => Refresh::Geometry,
        Refresh::WorkArea | Refresh::Position => Refresh::Position,
    };
    let rank = |r| match r {
        Refresh::Explorer => 2,
        Refresh::Geometry => 1,
        _ => 0,
    };
    Some(cur.filter(|&c| rank(c) >= rank(r)).unwrap_or(r))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_the_work_area_already_observed_after_docking() {
        let bounds = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let area = Some((bounds, RECT { bottom: 1032, ..bounds }));
        assert!(!work_area_changed(area, area));
        assert!(!work_area_changed(area, None));
        assert!(work_area_changed(None, area));
        assert!(work_area_changed(area, Some((bounds, bounds))));
    }

    #[test]
    fn pending_explorer_is_never_replaced() {
        for r in [Refresh::Geometry, Refresh::Dpi(144), Refresh::WorkArea, Refresh::Position] {
            assert_eq!(pend(Some(Refresh::Explorer), r), Some(Refresh::Explorer));
        }
        assert_eq!(pend(Some(Refresh::Position), Refresh::Explorer), Some(Refresh::Explorer));
    }

    #[test]
    fn position_is_queued_during_refresh() {
        assert_eq!(pend(None, Refresh::Position), Some(Refresh::Position));
        assert_eq!(pend(None, Refresh::WorkArea), Some(Refresh::Position));
        assert_eq!(pend(Some(Refresh::Geometry), Refresh::Position), Some(Refresh::Geometry));
        assert_eq!(pend(Some(Refresh::Position), Refresh::Dpi(120)), Some(Refresh::Geometry));
        assert_eq!(pend(None, Refresh::Dpi(120)), Some(Refresh::Geometry));
    }
}
