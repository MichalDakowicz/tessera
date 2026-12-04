//! Enter on the open Start menu. While the menu still slides in, the scan batches wait for the
//! slide to end (see `start_take`), so the selection is not the one the menu will settle on: the
//! press is held and acts on that selection once the slide ends, or is dropped if there is none.

use super::start_activate::activate;
use super::*;

/// An Enter waiting for the open slide to end, and whether this open already launched.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Held {
    waiting: bool,
    launched: bool,
}

impl Held {
    /// Enter was pressed: true when it acts now, false when it waits for the slide.
    fn press(&mut self, sliding: bool) -> bool {
        self.waiting = sliding;
        !sliding
    }

    /// Newer input replaces a waiting Enter.
    fn supersede(&mut self) {
        self.waiting = false;
    }

    /// The slide ended: whether an Enter was waiting. It acts only once.
    fn take(&mut self) -> bool {
        std::mem::take(&mut self.waiting)
    }

    /// Something is about to launch: true for the first only, so nothing else launches while
    /// `ShellExecuteW` pumps messages before the menu is dismissed.
    fn claim(&mut self) -> bool {
        self.waiting = false;
        !std::mem::replace(&mut self.launched, true)
    }
}

/// Whether input in the search box drops a waiting Enter: a mouse press, a key other than
/// Enter, or the start of IME composition.
pub(super) fn cancels(msg: u32, wparam: WPARAM) -> bool {
    match msg {
        WM_KEYDOWN | WM_SYSKEYDOWN => wparam.0 != VK_RETURN.0 as usize,
        WM_LBUTTONDOWN
        | WM_LBUTTONDBLCLK
        | WM_RBUTTONDOWN
        | WM_RBUTTONDBLCLK
        | WM_MBUTTONDOWN
        | WM_MBUTTONDBLCLK
        | WM_XBUTTONDOWN
        | WM_XBUTTONDBLCLK
        | WM_IME_STARTCOMPOSITION => true,
        _ => false,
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

/// Claim the one launch of the open menu `hwnd`; false when it already launched or is closing.
pub(super) fn claim(hwnd: HWND) -> bool {
    held(hwnd, Held::claim) == Some(true)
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
    fn newer_search_box_input_drops_a_waiting_enter() {
        for key in [VK_LEFT, VK_RIGHT, VK_HOME, VK_END, VK_DELETE, VK_SHIFT, VK_DOWN, VK_ESCAPE] {
            assert!(cancels(WM_KEYDOWN, WPARAM(key.0 as usize)), "{key:?}");
        }
        assert!(cancels(WM_SYSKEYDOWN, WPARAM(VK_LEFT.0 as usize)));
        for msg in [WM_LBUTTONDOWN, WM_LBUTTONDBLCLK, WM_RBUTTONDOWN, WM_MBUTTONDOWN, WM_IME_STARTCOMPOSITION] {
            assert!(cancels(msg, WPARAM(0)), "{msg}");
        }
        assert!(!cancels(WM_KEYDOWN, WPARAM(VK_RETURN.0 as usize)), "Enter itself keeps waiting");
        for msg in [WM_KEYUP, WM_CHAR, WM_MOUSEMOVE, WM_LBUTTONUP, WM_PAINT] {
            assert!(!cancels(msg, WPARAM(0)), "{msg}");
        }
    }

    #[test]
    fn one_open_launches_once_and_drops_the_waiting_enter() {
        let mut h = Held::default();
        h.press(true);
        assert!(h.claim());
        assert!(!h.take(), "the slide ending during the launch finds nothing waiting");
        assert!(h.press(false));
        assert!(!h.claim(), "a second activation does not launch");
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
