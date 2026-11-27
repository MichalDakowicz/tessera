//! Keep the bar out of the way of fullscreen apps on its display.

use super::*;
use std::cell::Cell;
use windows::Win32::Graphics::Dwm::DWMWA_EXTENDED_FRAME_BOUNDS;

thread_local! {
    /// The window below which the bar was successfully demoted.
    static FULLSCREEN: Cell<Option<HWND>> = const { Cell::new(None) };
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Keep,
    Demote,
    Restore,
}

/// Explorer sends ABN_FULLSCREENAPP for fullscreen windows on any display, and spuriously
/// when the desktop takes focus (Win+D). Only a real window on the bar's display counts.
fn notification(demoted: bool, open: bool, same_monitor: bool, class: &str, window_alive: bool) -> Action {
    if open && window_alive && same_monitor && !matches!(class, "" | "Progman" | "WorkerW") {
        Action::Demote
    } else if !open && demoted {
        Action::Restore
    } else {
        Action::Keep
    }
}

fn restore_after_dock(
    demoted: bool,
    same_monitor: bool,
    window_alive: bool,
    fresh_registration: bool,
    still_fullscreen: bool,
) -> bool {
    if !demoted {
        return fresh_registration;
    }
    !window_alive || !same_monitor || (fresh_registration && !still_fullscreen)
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
    let demoted = FULLSCREEN.get().is_some();
    let (fg, action) = if open {
        let fg = GetForegroundWindow();
        let alive = fg != hwnd && IsWindow(Some(fg)).as_bool();
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
        let same = alive && !monitor.is_invalid() && MonitorFromWindow(fg, MONITOR_DEFAULTTONULL) == monitor;
        let class = if same { class_name(fg) } else { String::new() };
        (fg, notification(demoted, open, same, &class, alive))
    } else {
        (HWND::default(), notification(demoted, open, false, "", false))
    };

    match action {
        Action::Keep => {}
        Action::Restore => restore(hwnd),
        Action::Demote => {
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
    }
}

/// Called on the live bar after docking, with no STATE borrowed across a z-order change.
/// Fresh Explorer registrations also check whether the remembered window still covers the display.
pub(crate) unsafe fn reconcile(hwnd: HWND, fresh_registration: bool) {
    let remembered = FULLSCREEN.get();
    let (alive, same, still_fullscreen) = if let Some(window) = remembered {
        let alive = IsWindow(Some(window)).as_bool();
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
        let same = alive && !monitor.is_invalid() && MonitorFromWindow(window, MONITOR_DEFAULTTONULL) == monitor;
        (alive, same, fresh_registration && same && covers_monitor(window, monitor))
    } else {
        (false, false, false)
    };
    if restore_after_dock(remembered.is_some(), same, alive, fresh_registration, still_fullscreen) {
        restore(hwnd);
    }
}

/// Read the bounds of the remembered window and its monitor without dispatching messages.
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
    fn demotes_only_for_real_windows_on_the_bar_display() {
        for demoted in [false, true] {
            assert_eq!(notification(demoted, true, true, "UnrealWindow", true), Action::Demote);
            assert_eq!(notification(demoted, true, true, "UnrealWindow", false), Action::Keep);
            assert_eq!(notification(demoted, true, false, "UnrealWindow", true), Action::Keep);
            for class in ["", "Progman", "WorkerW"] {
                assert_eq!(notification(demoted, true, true, class, true), Action::Keep);
            }
        }
    }

    #[test]
    fn fullscreen_exit_restores_only_after_a_demotion() {
        assert_eq!(notification(true, false, false, "", false), Action::Restore);
        assert_eq!(notification(false, false, false, "", false), Action::Keep);
    }

    #[test]
    fn redock_or_duplicate_registration_restores_if_the_window_is_gone_or_elsewhere() {
        assert!(!restore_after_dock(false, false, false, false, false));
        assert!(!restore_after_dock(true, true, true, false, false));
        assert!(restore_after_dock(true, false, true, false, false));
        assert!(restore_after_dock(true, false, false, false, false));
    }

    #[test]
    fn fresh_registration_preserves_only_a_window_still_fullscreen_on_the_display() {
        assert!(restore_after_dock(false, false, false, true, false));
        assert!(restore_after_dock(true, true, true, true, false));
        assert!(restore_after_dock(true, false, true, true, true));
        assert!(restore_after_dock(true, false, false, true, false));
        assert!(!restore_after_dock(true, true, true, true, true));
    }
}
