//! Enter on the open Start menu. While the menu still slides in, the scan batches wait for the
//! slide to end (see `start_take`), so the selection is not the one the menu will settle on: the
//! press is held and acts on that selection once the slide ends, or is dropped if there is none.

use super::start_activate::activate;
use super::*;

/// An Enter waiting for the open slide to end.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Held(bool);

impl Held {
    /// Enter was pressed: true when it acts now, false when it waits for the slide.
    fn press(&mut self, sliding: bool) -> bool {
        self.0 = sliding;
        !sliding
    }

    /// Newer input (typing, another key, a click) replaces a waiting Enter.
    fn supersede(&mut self) {
        self.0 = false;
    }

    /// The slide ended: whether an Enter was waiting. It acts only once.
    fn take(&mut self) -> bool {
        std::mem::take(&mut self.0)
    }
}

/// What Enter acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Foot(Foot),
    Item(usize),
}

/// The footer holds the selection over the content; with neither, Enter does nothing.
fn target(foot: Option<Foot>, sel: Option<usize>) -> Option<Target> {
    foot.map(Target::Foot).or(sel.map(Target::Item))
}

/// Run `f` on the waiting Enter of the menu `hwnd`, unless it is closing.
fn held<R>(hwnd: HWND, f: impl FnOnce(&mut Held) -> R) -> Option<R> {
    START.with(|st| st.borrow_mut().as_mut().filter(|st| st.win == hwnd && !st.closing).map(|st| f(&mut st.enter)))
}

/// Enter pressed in the menu `hwnd`. No state borrow may be held.
pub(super) unsafe fn press(hwnd: HWND) {
    let sliding = popover::motion::running(hwnd);
    if held(hwnd, |h| h.press(sliding)) == Some(true) {
        act(hwnd);
    }
}

/// Forget a waiting Enter.
pub(super) fn supersede(hwnd: HWND) {
    held(hwnd, Held::supersede);
}

/// The open slide of `hwnd` ended and its queued batches are applied. No state borrow may be
/// held.
pub(super) unsafe fn settled(hwnd: HWND) {
    if held(hwnd, Held::take) == Some(true) {
        act(hwnd);
    }
}

/// Act on the selection as it is now.
unsafe fn act(hwnd: HWND) {
    // The footer selection as shown: the gear when a reload hid a selected account.
    let foot = start_keys::foot_sel();
    let sel = START.with(|st| st.borrow().as_ref().filter(|st| st.win == hwnd).and_then(|st| st.sel));
    // Neither borrow is held: both actions launch or open a menu.
    match target(foot, sel) {
        Some(Target::Foot(f)) => start_footer::activate(hwnd, f),
        Some(Target::Item(i)) => activate(hwnd, i),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_on_a_settled_menu_acts_at_once_and_leaves_nothing_waiting() {
        let mut h = Held::default();
        assert!(h.press(false));
        assert!(!h.take());
    }

    #[test]
    fn enter_during_the_slide_waits_and_acts_once() {
        let mut h = Held::default();
        assert!(!h.press(true));
        assert!(!h.press(true), "a second Enter does not act either");
        assert!(h.take());
        assert!(!h.take());
    }

    #[test]
    fn newer_input_drops_a_waiting_enter() {
        let mut h = Held::default();
        h.press(true);
        h.supersede();
        assert!(!h.take());
    }

    #[test]
    fn a_slide_without_enter_acts_on_nothing() {
        assert!(!Held::default().take());
    }

    #[test]
    fn enter_with_nothing_selected_is_ignored() {
        assert_eq!(target(None, None), None);
        assert_eq!(target(None, Some(2)), Some(Target::Item(2)));
        assert_eq!(target(Some(Foot::Power), Some(2)), Some(Target::Foot(Foot::Power)));
    }
}
