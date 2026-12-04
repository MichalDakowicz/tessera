//! The Start button press between its down and up, and the press-close debounce, as pure state.
//! Times are `GetTickCount64` milliseconds; `start_click` feeds in what the bar and menu saw.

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
pub(super) struct Click {
    /// While the Start button is held: what its release there will do.
    pressed: Option<Press>,
    /// When the last press-close happened, for the debounce.
    closed: Option<u64>,
    /// When the menu lost activation to a press on the Start button that the bar has not seen
    /// as a button message yet.
    armed: Option<u64>,
    /// When a left press on the Start button asked to activate the bar (`WM_MOUSEACTIVATE`),
    /// the bar's record that the activation loss that follows comes from it.
    left_activate: Option<u64>,
}

impl Click {
    pub(super) const IDLE: Click = Click { pressed: None, closed: None, armed: None, left_activate: None };

    pub(super) fn down(&mut self, on_start: bool, open: bool, now: u64) {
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

    /// A press is about to activate the bar; `left_on_start` when it is the left button on the
    /// Start button. Any other press comes between two Start clicks.
    pub(super) fn mouse_activate(&mut self, left_on_start: bool, now: u64) {
        if left_on_start {
            self.left_activate = Some(now);
        } else {
            self.reset();
        }
    }

    /// Something else was clicked or switched to: the next Start press is an ordinary one.
    pub(super) fn reset(&mut self) {
        self.closed = None;
        self.armed = None;
        self.left_activate = None;
    }

    /// The menu lost activation; `to_bar` when the bar took it. Only a left press on the Start
    /// button that the bar recorded makes this a press-close; Alt+Tab, a right click, a click
    /// on another app or elsewhere on the bar does not.
    pub(super) fn lost_activation(&mut self, now: u64, to_bar: bool) {
        let recorded = fresh(self.left_activate.take(), now) || self.pressed.is_some();
        if to_bar && recorded {
            // The menu closes now, whether or not the bar has seen the press yet.
            self.closed = Some(now);
            if self.pressed.is_none() {
                self.armed = Some(now);
            }
        } else {
            self.reset();
        }
    }

    /// The press ended without a release on the bar (capture lost, mode cancelled).
    pub(super) fn cancel(&mut self) {
        self.pressed = None;
    }

    /// The left release; `open` when the menu is still open, so this release is what closes it.
    pub(super) fn up(&mut self, on_start: bool, shift: bool, open: bool, now: u64) -> Act {
        // Released elsewhere, or a release whose press began off the button (a drag).
        let Some(press) = self.pressed.take().filter(|_| on_start) else { return Act::Nothing };
        // A Shift+click always hands Start to Windows, however soon after a close it comes.
        if shift {
            self.closed = None;
            return Act::System;
        }
        match press {
            Press::Close => {
                // A close by activation loss keeps its own time, however long the press is held.
                if open {
                    self.closed = Some(now);
                }
                Act::Close
            }
            Press::Open => Act::Open,
            Press::Swallow => Act::Nothing,
        }
    }
}

#[cfg(test)]
#[path = "start_click_tests.rs"]
mod tests;
