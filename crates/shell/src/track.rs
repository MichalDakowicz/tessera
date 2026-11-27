//! Which `TrackMouseEvent` requests the bar has outstanding, so each mouse move asks again for
//! exactly the ones Windows has dropped.

use std::cell::Cell;

/// Outstanding requests. Windows ends both when it posts WM_MOUSELEAVE, and ends the hover
/// request when it posts WM_MOUSEHOVER.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tracking {
    /// A leave message is still due.
    pub leave: bool,
    /// A hover message is still due, or it came and the tip is up for this button.
    pub hover: bool,
}

/// The requests one mouse move has to make.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Ask {
    pub leave: bool,
    pub hover: bool,
}

impl Tracking {
    /// A mouse move. `changed`: the button under the pointer is a different one; `over`: the
    /// pointer is over a button; `inside`: the pointer is inside the bar's client rect (a move
    /// from outside only comes during the capture). A new button restarts the hover delay.
    /// Outside the bar a leave would be posted at once and asked for again on the next move,
    /// so it is asked for only once the pointer is back.
    pub(crate) fn moved(&mut self, changed: bool, over: bool, inside: bool) -> Ask {
        if changed {
            self.hover = false;
        }
        let ask = Ask { leave: inside && !self.leave, hover: over && !self.hover };
        self.leave |= ask.leave;
        self.hover |= ask.hover;
        ask
    }

    /// WM_MOUSEHOVER came; `shown` says whether it put the tip up. Without a tip (a press was
    /// in progress) the next move asks again.
    pub(crate) fn hovered(&mut self, shown: bool) {
        self.hover = shown;
    }

    /// The tip was hidden in place (a click): the next move asks for a new hover.
    pub(crate) fn tip_hidden(&mut self) {
        self.hover = false;
    }

    /// WM_MOUSELEAVE: both requests are over.
    pub(crate) fn left(&mut self) {
        *self = Self::default();
    }

    /// The capture ended. A leave that came while it was held may not have been asked for
    /// again, so the next move does.
    pub(crate) fn capture_ended(&mut self) {
        self.leave = false;
    }
}

thread_local! {
    /// The bar's requests. The bar is the only window that tracks the mouse this way.
    pub(crate) static TRACK: Cell<Tracking> = const { Cell::new(Tracking { leave: false, hover: false }) };
}

/// Apply `f` to the bar's tracking state.
pub(crate) fn with<R>(f: impl FnOnce(&mut Tracking) -> R) -> R {
    TRACK.with(|c| {
        let mut t = c.get();
        let r = f(&mut t);
        c.set(t);
        r
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: Ask = Ask { leave: true, hover: true };
    const NONE: Ask = Ask { leave: false, hover: false };

    #[test]
    fn a_click_lets_the_same_button_show_its_tip_again() {
        let mut t = Tracking::default();
        assert_eq!(t.moved(true, true, true), BOTH);
        // Moving within the button while the hover is due asks nothing more.
        assert_eq!(t.moved(false, true, true), NONE);
        t.hovered(true);
        assert_eq!(t.moved(false, true, true), NONE);
        t.tip_hidden();
        assert_eq!(t.moved(false, true, true), Ask { leave: false, hover: true });
        assert_eq!(t.moved(false, true, true), NONE);
    }

    #[test]
    fn a_hover_during_a_press_is_asked_for_again() {
        let mut t = Tracking::default();
        t.moved(true, true, true);
        t.hovered(false);
        assert_eq!(t.moved(false, true, true), Ask { leave: false, hover: true });
    }

    #[test]
    fn a_new_button_restarts_the_hover() {
        let mut t = Tracking::default();
        t.moved(true, true, true);
        t.hovered(true);
        assert_eq!(t.moved(true, true, true), Ask { leave: false, hover: true });
        // Onto empty bar: nothing to hover, the leave is still due.
        assert_eq!(t.moved(true, false, true), NONE);
        assert_eq!(t.moved(false, false, true), NONE);
    }

    #[test]
    fn leave_is_asked_for_again_on_empty_bar() {
        let mut t = Tracking::default();
        t.moved(true, true, true);
        t.left();
        // Back over empty bar space, same (no) button: the leave is still asked for.
        assert_eq!(t.moved(false, false, true), Ask { leave: true, hover: false });
        assert_eq!(t.moved(false, false, true), NONE);
        t.capture_ended();
        assert_eq!(t.moved(false, false, true), Ask { leave: true, hover: false });
    }

    #[test]
    fn a_captured_drag_off_the_bar_asks_for_the_leave_once_back() {
        let mut t = Tracking::default();
        t.moved(true, true, true);
        // Dragged off with the capture: the leave comes, and outside moves ask nothing.
        t.left();
        assert_eq!(t.moved(true, false, false), NONE);
        assert_eq!(t.moved(false, false, false), NONE);
        // Back over the bar: the leave is asked for again.
        assert_eq!(t.moved(false, false, true), Ask { leave: true, hover: false });
        assert_eq!(t.moved(false, false, true), NONE);
    }

    #[test]
    fn a_tip_closed_by_a_refresh_shows_again_on_the_same_button() {
        let mut t = Tracking::default();
        t.moved(true, true, true);
        t.hovered(true);
        // A bar move or DPI change hides the tip without the pointer leaving its button.
        t.tip_hidden();
        assert_eq!(t.moved(false, true, true), Ask { leave: false, hover: true });
    }
}
