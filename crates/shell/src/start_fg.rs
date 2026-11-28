//! Making the Start menu the foreground window, and keeping it there while it opens.
//!
//! The bar is `WS_EX_NOACTIVATE`, so a Start click leaves another app in the foreground, and
//! tessera may only take it under the `SetForegroundWindow` rules: in practice as the process
//! that received the last input event. Some holders refuse that anyway (a zero-height
//! ShellExperienceHost `CoreWindow` stuck in front was seen to), and the old order (show
//! with activation, then ask) left the menu active in its own thread only, where the next
//! activation change closed it as a focus loss.
//!
//! So the menu is shown without activation and asked for the foreground once; a refused call
//! is retried while sharing the holder thread's input state (`AttachThreadInput`), which puts
//! this thread on the foreground queue for that one call. Deactivations during that churn are
//! ignored, and one that arrives shortly after opening with no user input since is taken back
//! once instead of closing the menu.

use super::*;
use windows::Win32::System::SystemInformation::GetTickCount;

/// How long after opening a deactivation that no user input caused counts as stolen.
const GUARD_MS: u32 = 500;

/// The menu's opening state, as `WM_ACTIVATE` sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Guard {
    /// The menu is being brought to the foreground: deactivation now is its own churn.
    pub opening: bool,
    /// `GetTickCount` when the open began, just after the click that asked for it.
    pub opened_at: u32,
    /// A stolen activation was taken back already; the next loss closes the menu.
    pub reclaimed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Inactive {
    Ignore,
    Reclaim,
    Close,
}

/// What a `WA_INACTIVE` to the menu means. `now` and `last_input` (`GetLastInputInfo`) are
/// `GetTickCount` values, which wrap every 49.7 days.
pub(super) fn on_inactive(g: Guard, taker: focus::Taker, now: u32, last_input: u32) -> Inactive {
    if g.opening {
        return Inactive::Ignore;
    }
    // tessera's own windows only take the activation on purpose.
    let stranger = matches!(taker, focus::Taker::Foreign | focus::Taker::Nobody);
    let recent = now.wrapping_sub(g.opened_at) < GUARD_MS;
    let input_since = (last_input.wrapping_sub(g.opened_at) as i32) > 0;
    if stranger && recent && !input_since && !g.reclaimed {
        Inactive::Reclaim
    } else {
        Inactive::Close
    }
}

/// The window holding the foreground when the plain call left it there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Holder {
    pub tid: u32,
    pub own_thread: bool,
    pub hung: bool,
}

/// The thread to share input state with for a second try. None without a holder (the plain
/// call is allowed then), for this thread, or for a hung one: sharing its queue would stall
/// this one.
pub(super) fn attach_to(h: Option<Holder>) -> Option<u32> {
    h.filter(|h| h.tid != 0 && !h.own_thread && !h.hung).map(|h| h.tid)
}

fn with_guard<R>(win: HWND, f: impl FnOnce(&mut Guard) -> R) -> Option<R> {
    START.with(|st| st.borrow_mut().as_mut().filter(|st| st.win == win && !st.closing).map(|st| f(&mut st.guard)))
}

/// Bring the shown menu `win` to the foreground with the focus in `edit`; whether it got
/// there. Activation messages are sent to the menu, so no state borrow may be held.
pub(super) unsafe fn bring(win: HWND, edit: HWND) -> bool {
    with_guard(win, |g| g.opening = true);
    // SAFETY: windows of this thread; the attach is undone before `join` returns.
    let _ = SetForegroundWindow(win);
    if GetForegroundWindow() != win {
        if let Some(tid) = attach_to(holder()) {
            join(tid, win);
        }
    }
    let fg = GetForegroundWindow() == win;
    if fg {
        let _ = SetFocus(Some(edit));
    }
    with_guard(win, |g| g.opening = false);
    fg
}

/// The foreground window's thread, read with plain queries.
unsafe fn holder() -> Option<Holder> {
    let h = GetForegroundWindow();
    if h.0.is_null() {
        return None;
    }
    let tid = GetWindowThreadProcessId(h, None);
    Some(Holder { tid, own_thread: tid == GetCurrentThreadId(), hung: IsHungAppWindow(h).as_bool() })
}

/// Ask for the foreground while attached to `tid`'s input state, then detach at once. A call
/// across an integrity boundary fails and changes nothing.
unsafe fn join(tid: u32, win: HWND) {
    let me = GetCurrentThreadId();
    if AttachThreadInput(me, tid, true).as_bool() {
        let _ = BringWindowToTop(win);
        let _ = SetForegroundWindow(win);
        let _ = AttachThreadInput(me, tid, false);
    }
}

/// The menu `win` lost activation to `taker`: what to do about it. A reclaim is counted here
/// so a second loss closes the menu.
pub(super) unsafe fn inactive(win: HWND, taker: focus::Taker) -> Inactive {
    let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: `li` is a valid, sized struct. A failed read counts as input now: no reclaim.
    let now = GetTickCount();
    let last = if GetLastInputInfo(&mut li).as_bool() { li.dwTime } else { now.wrapping_add(1) };
    with_guard(win, |g| {
        let act = on_inactive(*g, taker, now, last);
        g.reclaimed |= act == Inactive::Reclaim;
        act
    })
    .unwrap_or(Inactive::Ignore)
}

#[cfg(test)]
mod tests {
    use super::*;
    use focus::Taker;

    const OPEN: Guard = Guard { opening: false, opened_at: 1_000, reclaimed: false };

    #[test]
    fn deactivation_while_opening_is_ignored() {
        let g = Guard { opening: true, ..OPEN };
        assert_eq!(on_inactive(g, Taker::Foreign, 1_010, 2_000), Inactive::Ignore);
        assert_eq!(on_inactive(g, Taker::Bar, 9_000, 9_000), Inactive::Ignore);
    }

    /// Nothing the user did since opening: a stranger took the activation, take it back once.
    #[test]
    fn early_loss_without_input_is_reclaimed_once() {
        assert_eq!(on_inactive(OPEN, Taker::Foreign, 1_050, 990), Inactive::Reclaim);
        assert_eq!(on_inactive(OPEN, Taker::Nobody, 1_499, 1_000), Inactive::Reclaim);
        let g = Guard { reclaimed: true, ..OPEN };
        assert_eq!(on_inactive(g, Taker::Foreign, 1_050, 990), Inactive::Close);
    }

    /// A click, key or mouse move after opening means the user moved on.
    #[test]
    fn loss_after_user_input_closes() {
        assert_eq!(on_inactive(OPEN, Taker::Foreign, 1_050, 1_001), Inactive::Close);
        assert_eq!(on_inactive(OPEN, Taker::Foreign, 1_050, 1_040), Inactive::Close);
    }

    #[test]
    fn late_loss_or_own_window_closes() {
        assert_eq!(on_inactive(OPEN, Taker::Foreign, 1_500, 990), Inactive::Close);
        assert_eq!(on_inactive(OPEN, Taker::Bar, 1_050, 990), Inactive::Close);
        assert_eq!(on_inactive(OPEN, Taker::BarMenu, 1_050, 990), Inactive::Close);
        assert_eq!(on_inactive(OPEN, Taker::OwnOther, 1_050, 990), Inactive::Close);
    }

    #[test]
    fn tick_wrap_is_handled() {
        let g = Guard { opened_at: u32::MAX - 10, ..OPEN };
        assert_eq!(on_inactive(g, Taker::Foreign, 20, u32::MAX - 20), Inactive::Reclaim);
        assert_eq!(on_inactive(g, Taker::Foreign, 20, 5), Inactive::Close);
    }

    #[test]
    fn attaches_only_to_a_live_foreign_thread() {
        let h = Holder { tid: 42, own_thread: false, hung: false };
        assert_eq!(attach_to(Some(h)), Some(42));
        assert_eq!(attach_to(None), None);
        assert_eq!(attach_to(Some(Holder { own_thread: true, ..h })), None);
        assert_eq!(attach_to(Some(Holder { hung: true, ..h })), None);
        assert_eq!(attach_to(Some(Holder { tid: 0, ..h })), None);
    }
}
