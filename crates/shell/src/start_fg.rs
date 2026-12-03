//! Making the Start menu the foreground window, and keeping it there while it opens.
//!
//! The bar is `WS_EX_NOACTIVATE`, so a Start click leaves another app in the foreground, and
//! tessera may only take it under the `SetForegroundWindow` rules: in practice as the process
//! that received the last input event. The old order (show with activation, then ask) left the
//! menu active in its own thread only, where the next activation change closed it as a focus
//! loss.
//!
//! So the menu is shown without activation (`SW_SHOWNA`) and asked for the foreground once with
//! `SetForegroundWindow` (never `AttachThreadInput`, which can deadlock this thread against a
//! foreign input queue). Deactivations during the open handshake are ignored, and one that
//! arrives shortly after opening with no user input since is taken back once instead of closing
//! the menu.

use super::*;
use windows::Win32::System::SystemInformation::GetTickCount;

/// How long after opening a deactivation that no user input caused counts as stolen.
const GUARD_MS: u32 = 500;

/// The menu's opening state, as `WM_ACTIVATE` sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Guard {
    /// The menu is being shown or brought to the foreground: deactivation now is its own churn.
    pub opening: bool,
    /// `GetTickCount` when the menu was shown.
    pub opened_at: u32,
    /// A stolen activation was taken back already; the next loss closes the menu.
    pub reclaimed: bool,
}

impl Guard {
    /// Initial guard state before `ShowWindow(SW_SHOWNA)` and `bring`.
    pub(super) const fn opening(opened_at: u32) -> Self {
        Self { opening: true, opened_at, reclaimed: false }
    }
}

/// Current 32-bit Windows tick count (`GetTickCount`), matching `LASTINPUTINFO::dwTime`.
pub(super) fn now_tick() -> u32 {
    // SAFETY: `GetTickCount` has no preconditions.
    unsafe { GetTickCount() }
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

fn with_guard<R>(win: HWND, f: impl FnOnce(&mut Guard) -> R) -> Option<R> {
    START.with(|st| st.borrow_mut().as_mut().filter(|st| st.win == win && !st.closing).map(|st| f(&mut st.guard)))
}

/// Bring the shown menu `win` to the foreground with the focus in `edit`; whether it got
/// there. Calls `SetForegroundWindow` once and never attaches to another thread's input
/// queue. Activation messages are sent synchronously, so no `STATE` or `START` borrow may be
/// held.
pub(super) unsafe fn bring(win: HWND, edit: HWND) -> bool {
    if with_guard(win, |g| g.opening = true).is_none() {
        return false;
    }
    // SAFETY: `win` and `edit` belong to this thread; no `STATE` or `START` borrow is held.
    let _ = SetForegroundWindow(win);
    if GetForegroundWindow() == win {
        let _ = SetFocus(Some(edit));
    }
    let fg = GetForegroundWindow() == win;
    with_guard(win, |g| g.opening = false);
    fg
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
}
