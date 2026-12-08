//! The running popover animations: at most one per window and two at once, each with a
//! generation so a finishing tick never cleans up a newer run started re-entrantly.

use std::cell::{Cell, RefCell};
#[cfg(test)]
use std::ffi::c_void;
use std::time::Instant;

#[cfg(test)]
use tessera_core::Edge;
use windows::Win32::Foundation::{HWND, POINT};

use super::super::animation::Phase;

pub(super) struct Run {
    pub hwnd: HWND,
    /// Monotonic generation so a finishing tick never cleans up a newer run created re-entrantly.
    pub id: u64,
    pub phase: Phase,
    /// The placed top-left in screen coordinates; open frames are offsets from it.
    pub home: POINT,
    /// Set on the first tick, which comes after the first paint (`WM_TIMER` is the lowest
    /// priority message), so the slide never starts before there is something to show.
    pub t0: Option<Instant>,
    pub alpha: u8,
}

thread_local! {
    /// At most Start and one popup animate at a time.
    static RUNS: RefCell<[Option<Run>; 2]> = const { RefCell::new([None, None]) };
    static NEXT_ID: Cell<u64> = const { Cell::new(0) };
}

pub(super) fn next_id() -> u64 {
    NEXT_ID.with(|n| {
        let id = n.get().wrapping_add(1);
        n.set(id);
        id
    })
}

pub(super) fn with_run<R>(hwnd: HWND, f: impl FnOnce(&mut Option<Run>) -> R) -> Option<R> {
    RUNS.with(|r| {
        let mut r = r.borrow_mut();
        let slot = r.iter_mut().find(|s| s.as_ref().is_some_and(|s| s.hwnd == hwnd))?;
        Some(f(slot))
    })
}

/// Whether `hwnd` has an open or close animation in flight.
pub(crate) fn running(hwnd: HWND) -> bool {
    with_run(hwnd, |_| ()).is_some()
}

/// Whether `hwnd` is fading out.
pub(crate) fn closing(hwnd: HWND) -> bool {
    with_run(hwnd, |s| s.as_ref().is_some_and(|s| matches!(s.phase, Phase::Close { .. }))).unwrap_or(false)
}

fn store_in(slots: &mut [Option<Run>; 2], run: Run) -> bool {
    let mine = slots.iter().position(|s| s.as_ref().is_some_and(|s| s.hwnd == run.hwnd));
    let Some(i) = mine.or_else(|| slots.iter().position(Option::is_none)) else { return false };
    slots[i] = Some(run);
    true
}

/// Remove `hwnd`'s run from `slots` only if its generation still matches `id`.
fn finish_in(slots: &mut [Option<Run>; 2], hwnd: HWND, id: u64) -> bool {
    let Some(slot) = slots.iter_mut().find(|s| s.as_ref().is_some_and(|r| r.hwnd == hwnd)) else {
        return false;
    };
    if slot.as_ref().is_some_and(|r| r.id == id) {
        *slot = None;
        true
    } else {
        false
    }
}

pub(super) fn store(run: Run) -> bool {
    RUNS.with(|r| store_in(&mut r.borrow_mut(), run))
}

pub(super) fn finish(hwnd: HWND, id: u64) -> bool {
    RUNS.with(|r| finish_in(&mut r.borrow_mut(), hwnd, id))
}

pub(super) fn is_id(hwnd: HWND, id: u64) -> bool {
    with_run(hwnd, |s| s.as_ref().is_some_and(|r| r.id == id)).unwrap_or(false)
}

/// Take `hwnd`'s open slide out of the running animations; a close fade stays.
pub(super) fn take_open(hwnd: HWND) -> Option<Run> {
    with_run(hwnd, |s| s.take_if(|r| matches!(r.phase, Phase::Open { .. }))).flatten()
}

#[cfg(test)]
pub(crate) struct TestRun {
    hwnd: HWND,
    id: u64,
}

#[cfg(test)]
impl TestRun {
    pub(crate) fn open(hwnd: HWND) -> Self {
        Self::start(hwnd, Phase::Open { edge: Edge::Bottom, travel: 16 })
    }

    pub(crate) fn close(hwnd: HWND) -> Self {
        Self::start(hwnd, Phase::Close { from: 255 })
    }

    fn start(hwnd: HWND, phase: Phase) -> Self {
        let id = next_id();
        assert!(store(Run { hwnd, id, phase, home: POINT::default(), t0: None, alpha: 255 }));
        Self { hwnd, id }
    }
}

#[cfg(test)]
impl Drop for TestRun {
    fn drop(&mut self) {
        finish(self.hwnd, self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(hwnd: HWND, id: u64, phase: Phase) -> Run {
        Run { hwnd, id, phase, home: POINT::default(), t0: None, alpha: 255 }
    }

    #[test]
    fn running_ends_when_this_windows_run_finishes() {
        let start = HWND(0x10 as *mut c_void);
        let popup = HWND(0x20 as *mut c_void);
        assert!(store(run(start, 1, Phase::Open { edge: Edge::Bottom, travel: 40 })));
        assert!(store(run(popup, 2, Phase::Close { from: 255 })));
        assert!(running(start));
        assert!(finish(start, 1));
        assert!(!running(start));
        assert!(running(popup));
        assert!(finish(popup, 2));
    }

    #[test]
    fn settling_keeps_the_styles_of_a_close_started_during_the_move() {
        let popup = HWND(0x30 as *mut c_void);
        let _open = TestRun::open(popup);
        assert!(take_open(popup).is_some());
        assert!(!running(popup), "settled: the styles come off");
        // The move re-entered and started a close fade: its styles stay.
        let _close = TestRun::close(popup);
        assert!(take_open(popup).is_none(), "a close fade is left to run");
        assert!(running(popup) && closing(popup));
    }

    #[test]
    fn finish_clears_only_the_matching_run_generation() {
        let a = HWND(0x10 as *mut c_void);
        let b = HWND(0x20 as *mut c_void);
        let open = Phase::Open { edge: Edge::Bottom, travel: 40 };
        let close = Phase::Close { from: 255 };
        let mut slots = [None, None];
        assert!(store_in(&mut slots, run(a, 1, open)));
        assert!(store_in(&mut slots, run(b, 2, open)));
        // Re-entrant dismissal replaces `a`'s open run with a newer close run.
        assert!(store_in(&mut slots, run(a, 3, close)));
        // The finishing open tick (id 1) must not clear the close run (id 3).
        assert!(!finish_in(&mut slots, a, 1));
        assert!(slots[0].as_ref().is_some_and(|r| r.hwnd == a && r.id == 3));
        // The close run itself finishes cleanly, leaving `b` untouched.
        assert!(finish_in(&mut slots, a, 3));
        assert!(!finish_in(&mut slots, a, 3));
        assert!(slots[1].as_ref().is_some_and(|r| r.hwnd == b && r.id == 2));
        assert!(finish_in(&mut slots, b, 2));
    }
}
