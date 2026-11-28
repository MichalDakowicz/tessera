//! What a left click on the Start button does: open the menu, or close it and keep it closed.
//!
//! The decision is made from the menu's state when the press began, not when the button comes
//! up. The same click can take the activation from the menu, and that close is delivered
//! before or after `WM_LBUTTONDOWN` depending on timing (an injected down and up 0 ms apart
//! often lands it after). Deciding at the release from the live state then saw a closed menu
//! and opened a new one.

use std::cell::Cell;

use super::*;

/// A press counts as the one that took the activation from the menu when it arrives within
/// this long of that close.
const PRESS_CLOSE_MS: u64 = 250;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Act {
    Open,
    Close,
    /// Shift was held: close tessera's menu if it is open and open the Windows Start instead.
    System,
    #[default]
    Nothing,
}

impl Act {
    /// A Shift+click always hands Start to Windows, whether tessera's menu was open or not.
    pub(crate) fn with_shift(self, shift: bool) -> Act {
        match self {
            Act::Open | Act::Close if shift => Act::System,
            a => a,
        }
    }
}

/// The press on the Start button between its down and up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Click {
    /// While the Start button is held: whether the menu was open when the press began (or
    /// had just lost the activation to it).
    pressed: Option<bool>,
    /// `GetTickCount64` when the menu lost activation with the pointer on the Start button and
    /// no press seen yet: the press that caused it is still on its way to the bar.
    armed: Option<u64>,
    /// `GetTickCount64` when a left press asked to activate the bar (`WM_MOUSEACTIVATE`), the
    /// bar's own record that the activation loss that follows comes from a left click.
    left_activate: Option<u64>,
}

impl Click {
    fn down(&mut self, on_start: bool, open: bool, now: u64) {
        // Both stamps are read from the live clock; a close stamped a tick after the press
        // (clock granularity) saturates to 0 and still counts.
        let lost = self.armed.take().is_some_and(|t| now.saturating_sub(t) < PRESS_CLOSE_MS);
        self.pressed = on_start.then_some(open || lost);
        self.left_activate = None;
    }

    /// A press is about to activate the bar; `left` when it is the left button.
    fn mouse_activate(&mut self, left: bool, now: u64) {
        self.left_activate = left.then_some(now);
    }

    /// The menu lost activation. Only a left press on the Start button that the bar has not
    /// seen yet arms anything; Alt+Tab, a right click or a click elsewhere leaves the next
    /// press alone. `left_held` is the live state of the left button.
    fn lost_activation(&mut self, now: u64, on_start: bool, left_held: bool) {
        let left = self.left_activate.take().is_some_and(|t| now.saturating_sub(t) < PRESS_CLOSE_MS) || left_held;
        if self.pressed.is_none() && on_start && left {
            self.armed = Some(now);
        }
    }

    /// The press ended without a release on the bar (capture lost, mode cancelled).
    fn cancel(&mut self) {
        self.pressed = None;
    }

    fn up(&mut self, on_start: bool) -> Act {
        match (self.pressed.take(), on_start) {
            (Some(true), true) => Act::Close,
            (Some(false), true) => Act::Open,
            // Released elsewhere, or a release whose press began off the button (a drag).
            _ => Act::Nothing,
        }
    }
}

thread_local! {
    static CLICK: Cell<Click> = const { Cell::new(Click { pressed: None, armed: None, left_activate: None }) };
}

fn with(f: impl FnOnce(&mut Click) -> Act) -> Act {
    CLICK.with(|c| {
        let mut v = c.get();
        let r = f(&mut v);
        c.set(v);
        r
    })
}

/// The bar saw a left press; `on_start` when it is on the Start button.
pub(crate) unsafe fn press(on_start: bool) {
    let open = is_open();
    let now = GetTickCount64();
    with(|c| {
        c.down(on_start, open, now);
        Act::Nothing
    });
}

/// The bar saw the left release; what the Start button should do now.
pub(crate) fn release(on_start: bool) -> Act {
    with(|c| c.up(on_start))
}

/// The bar lost the mouse capture or had its mode cancelled: forget the Start press, so a
/// later unpaired release over the button cannot act on it.
pub(crate) fn cancel() {
    with(|c| {
        c.cancel();
        Act::Nothing
    });
}

/// The bar got `WM_MOUSEACTIVATE`; `left` when a left press caused it.
pub(crate) unsafe fn mouse_activate(left: bool) {
    let now = GetTickCount64();
    with(|c| {
        c.mouse_activate(left, now);
        Act::Nothing
    });
}

/// The menu owned by `bar` lost activation. Runs inside a sent `WM_ACTIVATE`, so the bar
/// state may be borrowed further up the stack: only a free borrow is read.
pub(super) unsafe fn lost_activation(bar: HWND) {
    let on_start = cursor_on_start(bar);
    let held = left_held();
    let now = GetTickCount64();
    with(|c| {
        c.lost_activation(now, on_start, held);
        Act::Nothing
    });
}

/// Whether the logical left button is down now. `GetAsyncKeyState` reads the physical
/// buttons, so swapped buttons read the right one.
unsafe fn left_held() -> bool {
    // SAFETY: plain reads of system state.
    let vk = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
    GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000 != 0
}

/// Whether the pointer is over the bar's Start button now.
unsafe fn cursor_on_start(bar: HWND) -> bool {
    let mut p = POINT::default();
    // SAFETY: plain reads of the cursor and a window of this thread; a null bar fails both.
    if bar.0.is_null() || GetCursorPos(&mut p).is_err() || !ScreenToClient(bar, &mut p).as_bool() {
        return false;
    }
    let c = client_rect(bar);
    STATE.with(|s| {
        s.try_borrow().is_ok_and(|s| {
            BarLayout::with(c, &s, |layout| layout.buttons.iter().any(|b| b.kind == Kind::Start && contains(&b.r, p)))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bar is not activated: the menu stays open through the press, down and up 0 ms apart.
    #[test]
    fn instant_click_on_open_menu_closes() {
        let mut c = Click::default();
        c.down(true, true, 1_000);
        assert_eq!(c.up(true), Act::Close);
    }

    /// The press reaches the bar first and the activation loss closes the menu before the up.
    #[test]
    fn close_between_down_and_up_never_reopens() {
        let mut c = Click::default();
        c.down(true, true, 1_000);
        c.lost_activation(1_002, true, true);
        assert_eq!(c.up(true), Act::Close);
        // Nothing was armed by it: the next click opens the menu.
        c.down(true, false, 1_050);
        assert_eq!(c.up(true), Act::Open);
    }

    /// The activation loss is delivered a few ms before the bar sees the press.
    #[test]
    fn close_just_before_down_counts_as_this_press() {
        let mut c = Click::default();
        c.lost_activation(1_000, true, true);
        c.down(true, false, 1_003);
        assert_eq!(c.up(true), Act::Close);
        // A close stamped a tick after the press still counts.
        c.lost_activation(2_016, true, true);
        c.down(true, false, 2_000);
        assert_eq!(c.up(true), Act::Close);
    }

    #[test]
    fn alt_tab_then_quick_click_opens() {
        let mut c = Click::default();
        c.lost_activation(1_000, false, false);
        c.down(true, false, 1_050);
        assert_eq!(c.up(true), Act::Open);
    }

    #[test]
    fn old_close_does_not_swallow_a_later_press() {
        let mut c = Click::default();
        c.lost_activation(1_000, true, true);
        c.down(true, false, 1_250);
        assert_eq!(c.up(true), Act::Open);
    }

    #[test]
    fn closed_menu_opens_and_open_menu_closes() {
        let mut c = Click::default();
        c.down(true, false, 0);
        assert_eq!(c.up(true), Act::Open);
        c.down(true, true, 500);
        assert_eq!(c.up(true), Act::Close);
    }

    #[test]
    fn release_off_the_button_or_without_its_press_does_nothing() {
        let mut c = Click::default();
        c.down(true, true, 0);
        assert_eq!(c.up(false), Act::Nothing);
        // A drag from a pin released on Start.
        c.down(false, false, 10);
        assert_eq!(c.up(true), Act::Nothing);
        assert_eq!(c.up(true), Act::Nothing, "a stray release has no press");
    }

    /// A press elsewhere consumes an armed close, so it cannot leak into a later Start press.
    #[test]
    fn press_elsewhere_clears_the_armed_close() {
        let mut c = Click::default();
        c.lost_activation(1_000, true, true);
        c.down(false, false, 1_010);
        assert_eq!(c.up(false), Act::Nothing);
        c.down(true, false, 1_100);
        assert_eq!(c.up(true), Act::Open);
    }

    /// A press released outside the bar ends with the capture; a later stray release over
    /// Start must not act on it.
    #[test]
    fn cancelled_press_does_not_act_on_a_stray_release() {
        let mut c = Click::default();
        c.down(true, false, 0);
        c.cancel();
        assert_eq!(c.up(true), Act::Nothing);
        c.down(true, true, 100);
        c.cancel();
        assert_eq!(c.up(true), Act::Nothing);
    }

    /// Right-click activation or Alt+Tab with the pointer resting on Start arms nothing.
    #[test]
    fn only_a_left_press_arms_the_close() {
        let mut c = Click::default();
        c.mouse_activate(false, 990);
        c.lost_activation(1_000, true, false);
        c.down(true, false, 1_050);
        assert_eq!(c.up(true), Act::Open, "right click");
        c.lost_activation(2_000, true, false);
        c.down(true, false, 2_050);
        assert_eq!(c.up(true), Act::Open, "keyboard switch");
        // The bar's own record of a left press counts when the button is already up again.
        c.mouse_activate(true, 2_990);
        c.lost_activation(3_000, true, false);
        c.down(true, false, 3_003);
        assert_eq!(c.up(true), Act::Close, "injected left click");
        // A stale left record does not count.
        c.mouse_activate(true, 4_000);
        c.lost_activation(4_300, true, false);
        c.down(true, false, 4_310);
        assert_eq!(c.up(true), Act::Open, "stale record");
    }

    #[test]
    fn shift_hands_start_to_windows() {
        assert_eq!(Act::Open.with_shift(true), Act::System);
        assert_eq!(Act::Close.with_shift(true), Act::System);
        assert_eq!(Act::Nothing.with_shift(true), Act::Nothing);
        assert_eq!(Act::Open.with_shift(false), Act::Open);
        assert_eq!(Act::Close.with_shift(false), Act::Close);
    }
}
