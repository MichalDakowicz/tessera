//! Give focus back to the app that was active before a tessera menu took it, the way the
//! Windows Start menu does when it closes without launching anything.

use super::*;

thread_local! {
    /// Set while a right-button press is activating the bar: its context menu takes the focus
    /// next, so a menu losing activation to it must not hand the focus elsewhere first.
    static BAR_MENU_PRESS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Mark (or clear) a right-button press on the bar. The bar sets it from `WM_MOUSEACTIVATE`,
/// before any activation change, and clears it once the press arrives.
pub(crate) fn bar_menu_press(on: bool) {
    BAR_MENU_PRESS.set(on);
}

/// Why a menu closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Close {
    /// Escape, or a toggle click on the button that opened it.
    Cancel,
    /// Something was launched or a command run; that owns the foreground now.
    Launch,
    /// The bar moved or its DPI changed, so the menu's geometry is stale.
    GeometryChanged,
    /// Windows kept the foreground elsewhere, so the menu could not take it.
    Refused,
    /// The menu lost activation to this window.
    Activated(Taker),
}

/// Who took the activation when a menu lost it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Taker {
    /// No window is foreground.
    Nobody,
    /// The bar that owns the menu.
    Bar,
    /// The bar, activated by a right-button press: its context menu takes the focus.
    BarMenu,
    /// Another tessera window (a popup, a menu) that asked for the focus on purpose.
    OwnOther,
    /// A window of another process: the user switched apps.
    Foreign,
}

/// The window remembered when the menu opened, as it is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Prev {
    pub alive: bool,
    pub minimised: bool,
}

/// Whether closing for `close` should hand the foreground back to `prev`.
pub(crate) fn should_restore(close: Close, prev: Option<Prev>) -> bool {
    let wanted = matches!(close, Close::Cancel | Close::Activated(Taker::Nobody | Taker::Bar));
    wanted && prev.is_some_and(|p| p.alive && !p.minimised)
}

/// A remembered window with the process and thread that owned it then, so a handle Windows
/// has since recycled for another window is not mistaken for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Saved {
    pub hwnd: HWND,
    pub pid: u32,
    pub tid: u32,
}

impl Saved {
    pub(crate) const NONE: Saved = Saved { hwnd: HWND(std::ptr::null_mut()), pid: 0, tid: 0 };
}

impl Default for Saved {
    fn default() -> Self {
        Saved::NONE
    }
}

/// Whether a window whose owner now reads `(pid, tid)` is still the one `saved` remembered.
/// A zero id means the handle no longer names a window.
pub(crate) fn same_owner(saved: &Saved, pid: u32, tid: u32) -> bool {
    tid != 0 && pid != 0 && pid == saved.pid && tid == saved.tid
}

/// The owning `(pid, tid)` of `h`, zeros for a stale or null handle.
unsafe fn owner(h: HWND) -> (u32, u32) {
    let mut pid = 0u32;
    // SAFETY: a stale or null handle only returns zero and leaves `pid` at zero.
    let tid = GetWindowThreadProcessId(h, Some(&mut pid));
    (pid, tid)
}

/// Whether `h` belongs to this process.
unsafe fn own(h: HWND) -> bool {
    owner(h).0 == GetCurrentProcessId()
}

/// The foreground window to come back to, or none when it is tessera's own or there is none.
pub(crate) unsafe fn remember() -> Saved {
    let h = GetForegroundWindow();
    let (pid, tid) = owner(h);
    if h.0.is_null() || pid == 0 || pid == GetCurrentProcessId() {
        Saved::NONE
    } else {
        Saved { hwnd: h, pid, tid }
    }
}

/// Classify the window that took activation from `me`, from a `WM_ACTIVATE` lparam. The
/// lparam can be null (another thread's window), so fall back to the foreground window.
pub(crate) unsafe fn taker(me: HWND, lparam: LPARAM, bar: HWND) -> Taker {
    let h = HWND(lparam.0 as *mut c_void);
    let h = if h.0.is_null() { GetForegroundWindow() } else { h };
    if h.0.is_null() || h == me {
        Taker::Nobody
    } else if h == bar && BAR_MENU_PRESS.get() {
        Taker::BarMenu
    } else if h == bar {
        Taker::Bar
    } else if own(h) {
        Taker::OwnOther
    } else {
        Taker::Foreign
    }
}

/// Hand the foreground back to `prev` if the close calls for it. `SetForegroundWindow` pumps
/// messages, so call this with no STATE or START borrow held.
pub(crate) unsafe fn hand_back(prev: Saved, close: Close) {
    let h = prev.hwnd;
    // SAFETY: `IsWindow`, `GetWindowThreadProcessId` and `IsIconic` accept stale handles and
    // only report on them.
    let state = (!h.0.is_null()).then(|| {
        let (pid, tid) = owner(h);
        let alive = IsWindow(Some(h)).as_bool() && same_owner(&prev, pid, tid);
        Prev { alive, minimised: alive && IsIconic(h).as_bool() }
    });
    if should_restore(close, state) {
        let _ = SetForegroundWindow(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: Option<Prev> = Some(Prev { alive: true, minimised: false });

    #[test]
    fn cancel_and_lost_to_nothing_or_bar_restore() {
        assert!(should_restore(Close::Cancel, UP));
        assert!(should_restore(Close::Activated(Taker::Nobody), UP));
        assert!(should_restore(Close::Activated(Taker::Bar), UP));
    }

    #[test]
    fn popup_close_focus_decisions() {
        // Blank bar and Escape cancel; an outside click or a popup swap owns focus itself.
        assert!(should_restore(Close::Cancel, UP));
        assert!(!should_restore(Close::Activated(Taker::Foreign), UP));
        assert!(!should_restore(Close::Activated(Taker::OwnOther), UP));
        assert!(!should_restore(Close::Cancel, Some(Prev { alive: false, minimised: false })));
        assert!(!should_restore(Close::Cancel, None));
    }

    #[test]
    fn launch_or_switch_leaves_focus_alone() {
        assert!(!should_restore(Close::Launch, UP));
        assert!(!should_restore(Close::GeometryChanged, UP));
        assert!(!should_restore(Close::Refused, UP));
        assert!(!should_restore(Close::Activated(Taker::Foreign), UP));
        assert!(!should_restore(Close::Activated(Taker::OwnOther), UP));
    }

    #[test]
    fn right_click_on_the_bar_leaves_focus_to_its_menu() {
        assert!(!should_restore(Close::Activated(Taker::BarMenu), UP));
    }

    #[test]
    fn gone_minimised_or_unknown_window_is_not_restored() {
        assert!(!should_restore(Close::Cancel, None));
        assert!(!should_restore(Close::Cancel, Some(Prev { alive: false, minimised: false })));
        assert!(!should_restore(Close::Cancel, Some(Prev { alive: true, minimised: true })));
    }

    #[test]
    fn recycled_handle_is_not_the_saved_window() {
        let saved = Saved { hwnd: HWND(8 as *mut c_void), pid: 40, tid: 41 };
        assert!(same_owner(&saved, 40, 41));
        assert!(!same_owner(&saved, 40, 99), "same process, other thread");
        assert!(!same_owner(&saved, 77, 41), "other process");
        assert!(!same_owner(&saved, 0, 0), "handle no longer a window");
        assert!(!same_owner(&Saved::NONE, 0, 0));
    }
}
