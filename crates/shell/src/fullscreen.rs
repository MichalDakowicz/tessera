//! Keep the bar out of the way of fullscreen apps on its display.

use super::*;
use std::cell::Cell;
use windows::Win32::Graphics::Dwm::DWMWA_EXTENDED_FRAME_BOUNDS;

thread_local! {
    /// The window below which the bar was successfully demoted.
    static FULLSCREEN: Cell<Option<HWND>> = const { Cell::new(None) };
}

/// Explorer sends ABN_FULLSCREENAPP for fullscreen windows on any display, and spuriously
/// when the desktop takes focus (Win+D).
fn should_demote(covers_bar_monitor: bool, class: &str) -> bool {
    covers_bar_monitor && !matches!(class, "" | "Progman" | "WorkerW")
}

fn should_restore(remembered_fullscreen: Option<bool>) -> bool {
    remembered_fullscreen == Some(false)
}

fn restore_after_dock(demoted: bool, same_monitor: bool, fresh_registration: bool, still_fullscreen: bool) -> bool {
    if !demoted {
        return fresh_registration;
    }
    !same_monitor || (fresh_registration && !still_fullscreen)
}

/// Class name of `hwnd`, empty if it is gone. Plain query, no messages dispatched.
unsafe fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = GetClassNameW(hwnd, &mut buf).max(0) as usize;
    String::from_utf16_lossy(&buf[..n])
}

/// ABN_FULLSCREENAPP on the live bar, on its UI thread with no STATE borrowed:
/// SetWindowPos and closing the transients dispatch messages.
pub(crate) unsafe fn notify(hwnd: HWND, open: bool) {
    if !open {
        restore_if_fullscreen_ended(hwnd);
        return;
    }

    let fg = GetForegroundWindow();
    let Some(monitor) = shared_monitor(hwnd, fg) else {
        return;
    };
    if !should_demote(covers_monitor(fg, monitor), &class_name(fg)) {
        return;
    }

    // Inserting below a normal window clears topmost in one call. Inserting below a
    // topmost window would inherit topmost, so use the top of the normal band there.
    let topmost = GetWindowLongPtrW(fg, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
    let below = if topmost { HWND_NOTOPMOST } else { fg };
    if set_z_order(hwnd, below) {
        FULLSCREEN.set(Some(fg));
        let _ = EndMenu();
        events::close_transients();
    }
}

/// Exit notifications can come from another monitor. Activation also catches a minimized
/// window when Explorer sends no exit notification. This can dispatch messages on the bar's UI
/// thread, so callers must release any STATE borrows first.
pub(crate) unsafe fn restore_if_fullscreen_ended(hwnd: HWND) {
    let remembered_fullscreen = FULLSCREEN
        .get()
        .map(|window| shared_monitor(hwnd, window).is_some_and(|monitor| covers_monitor(window, monitor)));
    if should_restore(remembered_fullscreen) {
        restore(hwnd);
    }
}

/// Called on the live bar after docking, with no STATE borrowed across a z-order change.
/// Fresh Explorer registrations also check whether the remembered window still covers the display.
pub(crate) unsafe fn reconcile(hwnd: HWND, fresh_registration: bool) {
    let remembered = FULLSCREEN.get();
    let monitor = remembered.and_then(|window| shared_monitor(hwnd, window));
    let still_fullscreen =
        fresh_registration && remembered.zip(monitor).is_some_and(|(window, monitor)| covers_monitor(window, monitor));
    if restore_after_dock(remembered.is_some(), monitor.is_some(), fresh_registration, still_fullscreen) {
        restore(hwnd);
    }
}

/// Find the monitor shared by the live bar and another live window.
unsafe fn shared_monitor(hwnd: HWND, window: HWND) -> Option<HMONITOR> {
    if window == hwnd || !IsWindow(Some(window)).as_bool() {
        return None;
    }
    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
    (!monitor.is_invalid() && MonitorFromWindow(window, MONITOR_DEFAULTTONULL) == monitor).then_some(monitor)
}

/// Read the bounds of the window and its monitor without dispatching messages.
unsafe fn covers_monitor(window: HWND, monitor: HMONITOR) -> bool {
    if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
        return false;
    }
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !GetMonitorInfoW(monitor, &mut info).as_bool() {
        return false;
    }
    let mut frame = RECT::default();
    // The visible frame excludes the invisible resize borders of a maximized window.
    let bounds = DwmGetWindowAttribute(
        window,
        DWMWA_EXTENDED_FRAME_BOUNDS,
        (&mut frame as *mut RECT).cast(),
        size_of::<RECT>() as u32,
    );
    if bounds.is_err() && GetWindowRect(window, &mut frame).is_err() {
        return false;
    }
    let screen = info.rcMonitor;
    frame.left <= screen.left && frame.top <= screen.top && frame.right >= screen.right && frame.bottom >= screen.bottom
}

/// Restore the live bar on its UI thread, with no STATE borrowed.
unsafe fn restore(hwnd: HWND) {
    if set_z_order(hwnd, HWND_TOPMOST) {
        FULLSCREEN.set(None);
    }
}

/// `hwnd` is the live bar on its UI thread. SetWindowPos can reenter its window procedure.
unsafe fn set_z_order(hwnd: HWND, after: HWND) -> bool {
    SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demotes_only_when_a_real_window_covers_the_bar_monitor() {
        assert!(should_demote(true, "UnrealWindow"));
        assert!(!should_demote(false, "UnrealWindow"));
        for class in ["", "Progman", "WorkerW"] {
            assert!(!should_demote(true, class));
        }
    }

    #[test]
    fn exit_on_another_monitor_keeps_the_bar_below_the_remembered_fullscreen_window() {
        assert!(!should_restore(Some(true)));
        assert!(should_restore(Some(false)));
    }

    #[test]
    fn activation_restores_a_demoted_bar_after_the_remembered_window_stops_covering_it() {
        assert!(should_restore(Some(false)));
        assert!(!should_restore(None));
    }

    #[test]
    fn redock_or_duplicate_registration_restores_if_the_window_is_gone_or_elsewhere() {
        assert!(!restore_after_dock(false, false, false, false));
        assert!(!restore_after_dock(true, true, false, false));
        assert!(restore_after_dock(true, false, false, false));
    }

    #[test]
    fn fresh_registration_preserves_only_a_window_still_fullscreen_on_the_display() {
        assert!(restore_after_dock(false, false, true, false));
        assert!(restore_after_dock(true, true, true, false));
        assert!(restore_after_dock(true, false, true, false));
        assert!(!restore_after_dock(true, true, true, true));
    }
}
