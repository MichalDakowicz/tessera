//! Keep the bar out of the way of fullscreen apps on its display.

use super::*;
use std::cell::Cell;

thread_local! {
    /// True while the bar is demoted below a fullscreen window.
    static FULLSCREEN: Cell<bool> = const { Cell::new(false) };
}

/// Explorer sends ABN_FULLSCREENAPP for fullscreen windows on any display, and spuriously
/// when the desktop takes focus (Win+D). Only a real window on the bar's display counts.
fn demotes(same_monitor: bool, class: &str) -> bool {
    same_monitor && class != "Progman" && class != "WorkerW"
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
    if open {
        let fg = GetForegroundWindow();
        let same = !fg.is_invalid() && MonitorFromWindow(fg, MONITOR_DEFAULTTONULL) == appbar::primary();
        if !demotes(same, &class_name(fg)) {
            return;
        }
        FULLSCREEN.set(true);
        let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
        let _ = EndMenu();
        events::close_transients();
    } else {
        restore(hwnd);
    }
}

/// Put the live bar back on top and forget any fullscreen demotion. Called when the
/// fullscreen window closes and when Explorer restarts (its state was lost with it).
pub(crate) unsafe fn restore(hwnd: HWND) {
    FULLSCREEN.set(false);
    let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demotes_only_for_real_windows_on_the_bar_display() {
        assert!(demotes(true, "UnrealWindow"));
        assert!(!demotes(false, "UnrealWindow"));
        assert!(!demotes(true, "Progman"));
        assert!(!demotes(true, "WorkerW"));
        assert!(!demotes(false, "WorkerW"));
    }
}
