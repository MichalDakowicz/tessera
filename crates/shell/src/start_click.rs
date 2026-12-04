//! What a left click on the Start button does: open the menu, or close it and keep it closed.
//!
//! The decision is made from the menu's state when the press began, not when the button comes
//! up. The same click can take the activation from the menu, and that close is delivered
//! before or after `WM_LBUTTONDOWN` depending on timing (an injected down and up 0 ms apart
//! often lands it after). Deciding at the release from the live state then saw a closed menu
//! and opened a new one.
//!
//! A press that closed the menu is also remembered: a second click within `PRESS_CLOSE_MS`
//! of it, during the close fade or just after, does nothing, so one close stays closed.

use std::cell::Cell;

use super::*;

/// A press counts as the one that took the activation from the menu when it arrives within
/// this long of that close, and a later press this soon after a press-close is swallowed.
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

/// Whether a stamp taken at `t` is still fresh. Stamps are read from the live clock, so one
/// taken a tick later than `now` (clock granularity) saturates to 0 and still counts.
fn fresh(t: Option<u64>, now: u64) -> bool {
    t.is_some_and(|t| now.saturating_sub(t) < PRESS_CLOSE_MS)
}

/// What the press on the Start button will do if it is released there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Press {
    Open,
    Close,
    /// Too soon after a press-close: neither opens nor extends the debounce.
    Swallow,
}

/// Decide a press on the Start button from the state when it began: `open` when the menu is
/// open, `lost` when it just lost the activation to this press, `closed` when a press closed
/// it moments ago.
fn on_press(open: bool, lost: bool, closed: bool) -> Press {
    if open || lost {
        Press::Close
    } else if closed {
        Press::Swallow
    } else {
        Press::Open
    }
}

/// The press on the Start button between its down and up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Click {
    /// While the Start button is held: what its release there will do.
    pressed: Option<Press>,
    /// `GetTickCount64` of the last press-close, for the debounce.
    closed: Option<u64>,
    /// `GetTickCount64` when the menu lost activation with the pointer on the Start button and
    /// no press seen yet: the press that caused it is still on its way to the bar.
    armed: Option<u64>,
    /// `GetTickCount64` when a left press asked to activate the bar (`WM_MOUSEACTIVATE`), the
    /// bar's own record that the activation loss that follows comes from a left click.
    left_activate: Option<u64>,
}

impl Click {
    fn down(&mut self, on_start: bool, open: bool, now: u64) {
        let lost = fresh(self.armed.take(), now);
        let act = on_press(open, lost, fresh(self.closed, now));
        // A press on an open menu starts a new close, and a press elsewhere ends the last
        // one: either way the older stamp goes.
        if open || !on_start {
            self.closed = None;
        }
        self.pressed = on_start.then_some(act);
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
        let left = fresh(self.left_activate.take(), now) || left_held;
        if on_start && left {
            // The menu closes now, whether or not the bar has seen the press yet.
            self.closed = Some(now);
            if self.pressed.is_none() {
                self.armed = Some(now);
            }
        }
    }

    /// The press ended without a release on the bar (capture lost, mode cancelled).
    fn cancel(&mut self) {
        self.pressed = None;
    }

    fn up(&mut self, on_start: bool, now: u64) -> Act {
        match (self.pressed.take(), on_start) {
            (Some(Press::Close), true) => {
                // Already stamped when the activation loss closed the menu at the press.
                if !fresh(self.closed, now) {
                    self.closed = Some(now);
                }
                Act::Close
            }
            (Some(Press::Open), true) => Act::Open,
            // Released elsewhere, or a release whose press began off the button (a drag).
            _ => Act::Nothing,
        }
    }
}

thread_local! {
    static CLICK: Cell<Click> = const { Cell::new(Click { pressed: None, closed: None, armed: None, left_activate: None }) };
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
    // SAFETY: a plain read of the system clock.
    let now = unsafe { GetTickCount64() };
    with(|c| c.up(on_start, now))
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
#[path = "start_click_tests.rs"]
mod tests;
