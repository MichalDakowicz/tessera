//! What a left click on the Start button does: open the menu, or close it and keep it closed.
//!
//! The decision is made from the menu's state when the press began, not when the button comes
//! up. The same click can take the activation from the menu, and that close is delivered
//! before or after `WM_LBUTTONDOWN` depending on timing (an injected down and up 0 ms apart
//! often lands it after). Deciding at the release from the live state then saw a closed menu
//! and opened a new one.
//!
//! A press that closed the menu is also remembered: a second click soon after it, during the
//! close fade or just after, does nothing, so one close stays closed. Any other click or app
//! switch in between forgets it. The decisions are in `start_click_state`.

use std::cell::Cell;

use super::*;

#[path = "start_click_state.rs"]
mod state;

pub(crate) use state::Act;
use state::Click;

thread_local! {
    static CLICK: Cell<Click> = const { Cell::new(Click::IDLE) };
}

fn with<R>(f: impl FnOnce(&mut Click) -> R) -> R {
    CLICK.with(|c| {
        let mut v = c.get();
        let r = f(&mut v);
        c.set(v);
        r
    })
}

fn now() -> u64 {
    // SAFETY: a plain read of the system clock.
    unsafe { GetTickCount64() }
}

/// The bar saw a left press; `on_start` when it is on the Start button.
pub(crate) fn press(on_start: bool) {
    let (open, now) = (is_open(), now());
    with(|c| c.down(on_start, open, now));
}

/// The bar saw the left release; what the Start button should do now.
pub(crate) fn release(on_start: bool, shift: bool) -> Act {
    let (open, now) = (is_open(), now());
    with(|c| c.up(on_start, shift, open, now))
}

/// The bar lost the mouse capture or had its mode cancelled: forget the Start press, so a
/// later unpaired release over the button cannot act on it.
pub(crate) fn cancel() {
    with(Click::cancel);
}

/// The bar saw a right or middle press.
pub(crate) fn reset() {
    with(Click::reset);
}

/// The bar got `WM_MOUSEACTIVATE`; `left` when a left press caused it.
pub(crate) unsafe fn mouse_activate(bar: HWND, left: bool) {
    let (on_start, now) = (left && cursor_on_start(bar), now());
    with(|c| c.mouse_activate(on_start, now));
}

/// The menu lost activation; `to_bar` when its bar took it.
pub(super) fn lost_activation(to_bar: bool) {
    let now = now();
    with(|c| c.lost_activation(now, to_bar));
}

/// Whether the pointer is over the bar's Start button now. The bar state may be borrowed
/// further up the stack of a sent message: only a free borrow is read.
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
