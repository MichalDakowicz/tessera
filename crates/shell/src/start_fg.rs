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

/// Tick count of the last user input event (`GetLastInputInfo`), or `None` if the query fails.
fn last_input_tick() -> Option<u32> {
    let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: `li` is valid and `cbSize` is initialized to its exact byte size.
    unsafe { GetLastInputInfo(&mut li).as_bool().then_some(li.dwTime) }
}

/// Whether `now` is still inside the 500 ms opening window that began at `opened_at`.
/// Both are 32-bit `GetTickCount` values, which wrap every 49.7 days.
pub(super) fn within_window(opened_at: u32, now: u32) -> bool {
    now.wrapping_sub(opened_at) < GUARD_MS
}

/// Whether `last_input` (`GetLastInputInfo`) is at or after `opened_at`, handling 32-bit
/// tick wraparound via signed `wrapping_sub`. Uses `>=` so input in the same tick as open
/// blocks reclaim; `None` (query failed) counts as input so the menu never steals focus.
pub(super) fn input_since(opened_at: u32, last_input: Option<u32>) -> bool {
    last_input.is_none_or(|t| (t.wrapping_sub(opened_at) as i32) >= 0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Inactive {
    Ignore,
    Reclaim,
    Close,
}

/// What a `WA_INACTIVE` to the menu means. `now` and `last_input` (`GetLastInputInfo`) are
/// `GetTickCount` values, which wrap every 49.7 days.
pub(super) fn on_inactive(g: Guard, taker: focus::Taker, now: u32, last_input: Option<u32>) -> Inactive {
    if g.opening {
        return Inactive::Ignore;
    }
    // tessera's own windows only take the activation on purpose.
    let stranger = matches!(taker, focus::Taker::Foreign | focus::Taker::Nobody);
    if stranger && within_window(g.opened_at, now) && !input_since(g.opened_at, last_input) && !g.reclaimed {
        Inactive::Reclaim
    } else {
        Inactive::Close
    }
}

/// Close reason for a `WA_INACTIVE` decision (`posted` is whether `PostMessageW` succeeded
/// when `Inactive::Reclaim` was chosen), or `None` when the menu stays open.
pub(super) fn inactive_close(act: Inactive, taker: focus::Taker, posted: bool) -> Option<focus::Close> {
    match act {
        Inactive::Ignore => None,
        Inactive::Reclaim if posted => None,
        Inactive::Reclaim => Some(focus::Close::Refused),
        Inactive::Close => Some(focus::Close::Activated(taker)),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reclaim {
    /// Menu is already foreground (or mid-open); keep it open.
    Keep,
    /// Still inside the 500 ms open window with no user input since open: try to reclaim.
    Try,
    /// Open window expired or user input occurred since open: honor the focus loss.
    Abandon,
}

/// Re-check before running a posted reclaim.
pub(super) fn on_reclaim(g: Guard, already_fg: bool, now: u32, last_input: Option<u32>) -> Reclaim {
    if g.opening || already_fg {
        Reclaim::Keep
    } else if within_window(g.opened_at, now) && !input_since(g.opened_at, last_input) {
        Reclaim::Try
    } else {
        Reclaim::Abandon
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReclaimOutcome {
    /// Menu is foreground again (or already closed/closing).
    Kept,
    /// Re-check failed (outside open window or user input since open); close as focus loss.
    Abandoned,
    /// Re-check passed, `SetForegroundWindow` ran once and was refused.
    Refused,
}

/// Close reason for a `WM_START_RECLAIM` outcome, or `None` when the menu stays open.
/// `Abandoned` maps to `Activated(taker)` so `start_click` toggle bookkeeping and focus
/// hand-back run as for a normal deactivation; `Refused` leaves focus alone.
pub(super) fn reclaim_close(outcome: ReclaimOutcome, taker: focus::Taker) -> Option<focus::Close> {
    match outcome {
        ReclaimOutcome::Kept => None,
        ReclaimOutcome::Abandoned => Some(focus::Close::Activated(taker)),
        ReclaimOutcome::Refused => Some(focus::Close::Refused),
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
pub(super) fn inactive(win: HWND, taker: focus::Taker) -> Inactive {
    let now = now_tick();
    let last = last_input_tick();
    with_guard(win, |g| {
        let act = on_inactive(*g, taker, now, last);
        g.reclaimed |= act == Inactive::Reclaim;
        act
    })
    .unwrap_or(Inactive::Ignore)
}

/// Run a posted foreground reclaim for `win`, re-checking the 500 ms open window and
/// `GetLastInputInfo` before calling `SetForegroundWindow`. `win` and `edit` must belong to
/// this thread, and no `STATE` or `START` borrow may be held.
pub(super) unsafe fn reclaim(win: HWND, edit: HWND) -> ReclaimOutcome {
    // SAFETY: `GetForegroundWindow` is a plain query on the UI thread.
    let already_fg = GetForegroundWindow() == win;
    let now = now_tick();
    let last = last_input_tick();
    let Some(guard) = with_guard(win, |g| *g) else {
        return ReclaimOutcome::Kept;
    };
    match on_reclaim(guard, already_fg, now, last) {
        Reclaim::Keep => ReclaimOutcome::Kept,
        Reclaim::Abandon => ReclaimOutcome::Abandoned,
        Reclaim::Try => {
            if bring(win, edit) {
                ReclaimOutcome::Kept
            } else {
                ReclaimOutcome::Refused
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use focus::{Close, Taker};

    const OPEN: Guard = Guard { opening: false, opened_at: 1_000, reclaimed: false };

    #[test]
    fn deactivation_while_opening_is_ignored() {
        let g = Guard::opening(1_000);
        assert_eq!(on_inactive(g, Taker::Foreign, 1_010, Some(2_000)), Inactive::Ignore);
        assert_eq!(on_inactive(g, Taker::Bar, 9_000, Some(9_000)), Inactive::Ignore);
    }

    /// Nothing the user did since opening: a stranger took the activation, take it back once.
    #[test]
    fn early_loss_without_input_is_reclaimed_once() {
        assert_eq!(on_inactive(OPEN, Taker::Foreign, 1_050, Some(990)), Inactive::Reclaim);
        assert_eq!(on_inactive(OPEN, Taker::Nobody, 1_499, Some(999)), Inactive::Reclaim);
        let g = Guard { reclaimed: true, ..OPEN };
        assert_eq!(on_inactive(g, Taker::Foreign, 1_050, Some(990)), Inactive::Close);
    }

    /// Input at the same tick as open (`>=`), after open, or an unreadable clock closes.
    #[test]
    fn loss_at_or_after_user_input_closes() {
        assert_eq!(on_inactive(OPEN, Taker::Foreign, 1_050, Some(1_000)), Inactive::Close);
        assert_eq!(on_inactive(OPEN, Taker::Nobody, 1_499, Some(1_000)), Inactive::Close);
        assert_eq!(on_inactive(OPEN, Taker::Foreign, 1_050, Some(1_001)), Inactive::Close);
        assert_eq!(on_inactive(OPEN, Taker::Foreign, 1_050, Some(1_040)), Inactive::Close);
        assert_eq!(on_inactive(OPEN, Taker::Foreign, 1_050, None), Inactive::Close);
    }

    #[test]
    fn late_loss_or_own_window_closes() {
        assert_eq!(on_inactive(OPEN, Taker::Foreign, 1_500, Some(990)), Inactive::Close);
        assert_eq!(on_inactive(OPEN, Taker::Bar, 1_050, Some(990)), Inactive::Close);
        assert_eq!(on_inactive(OPEN, Taker::BarMenu, 1_050, Some(990)), Inactive::Close);
        assert_eq!(on_inactive(OPEN, Taker::OwnOther, 1_050, Some(990)), Inactive::Close);
    }

    #[test]
    fn tick_wrap_comparison_handles_boundaries() {
        // Window check across wraparound.
        assert!(within_window(u32::MAX - 10, 488));
        assert!(!within_window(u32::MAX - 10, 489));
        assert!(!within_window(10, 9));

        // Input comparison (`>=`) across wraparound in both directions.
        assert!(!input_since(u32::MAX - 10, Some(u32::MAX - 11)));
        assert!(input_since(u32::MAX - 10, Some(u32::MAX - 10)));
        assert!(input_since(u32::MAX - 10, Some(5)));
        assert!(!input_since(0, Some(u32::MAX)));
        assert!(input_since(0, Some(0)));
        assert!(input_since(u32::MAX, Some(0)));
        assert!(!input_since(5, Some(u32::MAX - 10)));
        assert!(input_since(1_000, None));

        // End-to-end `on_inactive` across wraparound.
        let g = Guard { opened_at: u32::MAX - 10, ..OPEN };
        assert_eq!(on_inactive(g, Taker::Foreign, 20, Some(u32::MAX - 20)), Inactive::Reclaim);
        assert_eq!(on_inactive(g, Taker::Foreign, 20, Some(u32::MAX - 10)), Inactive::Close);
        assert_eq!(on_inactive(g, Taker::Foreign, 20, Some(5)), Inactive::Close);
    }

    #[test]
    fn posted_reclaim_rechecks_window_and_input() {
        assert_eq!(on_reclaim(OPEN, true, 9_000, Some(9_000)), Reclaim::Keep);
        assert_eq!(on_reclaim(Guard::opening(1_000), false, 9_000, Some(9_000)), Reclaim::Keep);
        assert_eq!(on_reclaim(OPEN, false, 1_499, Some(999)), Reclaim::Try);
        assert_eq!(on_reclaim(OPEN, false, 1_500, Some(999)), Reclaim::Abandon);
        assert_eq!(on_reclaim(OPEN, false, 1_050, Some(1_000)), Reclaim::Abandon);
        assert_eq!(on_reclaim(OPEN, false, 1_050, Some(1_020)), Reclaim::Abandon);
        assert_eq!(on_reclaim(OPEN, false, 1_050, None), Reclaim::Abandon);

        let wrapped = Guard { opened_at: u32::MAX - 10, ..OPEN };
        assert_eq!(on_reclaim(wrapped, false, 20, Some(u32::MAX - 20)), Reclaim::Try);
        assert_eq!(on_reclaim(wrapped, false, 20, Some(u32::MAX - 10)), Reclaim::Abandon);
        assert_eq!(on_reclaim(wrapped, false, 489, Some(u32::MAX - 20)), Reclaim::Abandon);
    }

    #[test]
    fn close_reason_distinguishes_refused_and_activated() {
        assert_eq!(inactive_close(Inactive::Ignore, Taker::Foreign, false), None);
        assert_eq!(inactive_close(Inactive::Reclaim, Taker::Foreign, true), None);
        assert_eq!(inactive_close(Inactive::Reclaim, Taker::Foreign, false), Some(Close::Refused));
        assert_eq!(inactive_close(Inactive::Reclaim, Taker::Nobody, false), Some(Close::Refused));
        assert_eq!(inactive_close(Inactive::Close, Taker::Bar, false), Some(Close::Activated(Taker::Bar)));
        assert_eq!(inactive_close(Inactive::Close, Taker::Foreign, false), Some(Close::Activated(Taker::Foreign)));

        assert_eq!(reclaim_close(ReclaimOutcome::Kept, Taker::Foreign), None);
        assert_eq!(reclaim_close(ReclaimOutcome::Abandoned, Taker::Bar), Some(Close::Activated(Taker::Bar)));
        assert_eq!(reclaim_close(ReclaimOutcome::Abandoned, Taker::BarMenu), Some(Close::Activated(Taker::BarMenu)));
        assert_eq!(reclaim_close(ReclaimOutcome::Abandoned, Taker::Foreign), Some(Close::Activated(Taker::Foreign)));
        assert_eq!(reclaim_close(ReclaimOutcome::Abandoned, Taker::Nobody), Some(Close::Activated(Taker::Nobody)));
        assert_eq!(reclaim_close(ReclaimOutcome::Refused, Taker::Foreign), Some(Close::Refused));
        assert_eq!(reclaim_close(ReclaimOutcome::Refused, Taker::Nobody), Some(Close::Refused));
    }
}
