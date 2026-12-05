//! Running a popover's open and close animation on its window.
//!
//! Mechanism: for the length of the animation only, the window is made layered and faded with
//! one constant alpha (`SetLayeredWindowAttributes`), and moved with `SetWindowPos`. Neither
//! repaints the content: DWM keeps the window's bitmap and composes it at the new place and
//! opacity, so a frame costs two cheap calls whatever the popover draws (opaque double buffer
//! or the per-pixel alpha frame). This is how `AnimateWindow(AW_BLEND)` fades, without its
//! blocking loop. When an open ends the layered style comes off again, so an open popover is
//! the same plain window as before, with its DWM rounding, shadow and backdrop.
//!
//! Timer: one `SetTimer` on the animated window, set when an animation starts and killed when
//! it ends or the window is destroyed. Nothing runs at idle. With the Windows setting
//! "Animation effects" off (`SPI_GETCLIENTAREAANIMATION`) nothing animates.
//!
//! Input: while opening, the window takes input as usual; the content moves with the window,
//! so a click lands on what is drawn under the pointer. While closing, the window is
//! `WS_EX_TRANSPARENT`: clicks fall through to what is below, and the owner ignores keys.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::time::Instant;

use tessera_core::Edge;
use windows::core::BOOL;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{RedrawWindow, RDW_ALLCHILDREN, RDW_FRAME, RDW_INVALIDATE, RDW_UPDATENOW};
use windows::Win32::UI::WindowsAndMessaging::*;

use super::animation::{frame, Phase};

/// Timer id on an animated popover; the grid popup's one-shot icon timer is the only other one.
pub(crate) const TIMER: usize = 0x7E55;
/// Requested tick; the system timer resolution (about 15.6 ms) rounds it up.
const TICK_MS: u32 = 10;

struct Run {
    hwnd: HWND,
    /// Monotonic generation so a finishing tick never cleans up a newer run created re-entrantly.
    id: u64,
    phase: Phase,
    /// The placed top-left in screen coordinates; open frames are offsets from it.
    home: POINT,
    /// Set on the first tick, which comes after the first paint (`WM_TIMER` is the lowest
    /// priority message), so the slide never starts before there is something to show.
    t0: Option<Instant>,
    alpha: u8,
}

thread_local! {
    /// At most Start and one popup animate at a time.
    static RUNS: RefCell<[Option<Run>; 2]> = const { RefCell::new([None, None]) };
    static NEXT_ID: Cell<u64> = const { Cell::new(0) };
}

fn next_id() -> u64 {
    NEXT_ID.with(|n| {
        let id = n.get().wrapping_add(1);
        n.set(id);
        id
    })
}

/// What a tick did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tick {
    /// No animation for this window (a stray timer was killed).
    Idle,
    Running,
    Opened,
    /// The close fade ended; the owner destroys the window now.
    Closed,
}

/// Whether Windows wants client-area animations ("Animation effects" in Settings).
pub(crate) fn enabled() -> bool {
    let mut on = BOOL(0);
    // SAFETY: `on` is a live BOOL, the size SPI_GETCLIENTAREAANIMATION writes.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::from_mut(&mut on).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_ok() && on.as_bool()
}

fn with_run<R>(hwnd: HWND, f: impl FnOnce(&mut Option<Run>) -> R) -> Option<R> {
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

/// Make `hwnd` layered (plus click-through), or plain again.
///
/// # Safety
///
/// `hwnd` must be a live window of this thread, with no state borrow held: the style change
/// sends `WM_STYLECHANGING` and `WM_STYLECHANGED`.
unsafe fn layered(hwnd: HWND, on: bool, through: bool) {
    let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    let bits = (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as isize;
    let want = if on { WS_EX_LAYERED.0 as isize } else { 0 } | if through { WS_EX_TRANSPARENT.0 as isize } else { 0 };
    if ex & bits != want {
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (ex & !bits) | want);
    }
}

/// # Safety
///
/// `hwnd` must be a live layered window of this thread.
unsafe fn set_alpha(hwnd: HWND, alpha: u8) {
    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
}

/// # Safety
///
/// `hwnd` must be a live window of this thread, with no state borrow held (it sends
/// `WM_WINDOWPOSCHANGED`).
unsafe fn move_to(hwnd: HWND, p: POINT) {
    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE;
    let _ = SetWindowPos(hwnd, None, p.x, p.y, 0, 0, flags);
}

/// Repaint `hwnd` now, after its layered style changed. Our popovers paint into a double
/// buffer, so this shows no partial frame.
///
/// # Safety
///
/// `hwnd` must be a live window of this thread, with no state borrow held (it sends `WM_PAINT`).
unsafe fn repaint(hwnd: HWND) {
    let _ = RedrawWindow(Some(hwnd), None, None, RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW);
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

fn store(run: Run) -> bool {
    RUNS.with(|r| store_in(&mut r.borrow_mut(), run))
}

fn finish(hwnd: HWND, id: u64) -> bool {
    RUNS.with(|r| finish_in(&mut r.borrow_mut(), hwnd, id))
}

fn is_id(hwnd: HWND, id: u64) -> bool {
    with_run(hwnd, |s| s.as_ref().is_some_and(|r| r.id == id)).unwrap_or(false)
}

/// Prepare the hidden, placed popover `hwnd` to open with a slide from the bar on `edge` over
/// `travel` px and a fade. Call before showing it. False when animations are off or the
/// timer could not be made; the window is then left as it was, to show at once.
///
/// # Safety
///
/// `hwnd` must be a live, hidden window of this thread, with no state borrow held.
pub(crate) unsafe fn open(hwnd: HWND, edge: Edge, travel: i32) -> bool {
    let mut r = RECT::default();
    if !enabled() || GetWindowRect(hwnd, &mut r).is_err() {
        return false;
    }
    let home = POINT { x: r.left, y: r.top };
    let phase = Phase::Open { edge, travel };
    let first = frame(phase, 0);
    let id = next_id();
    if !store(Run { hwnd, id, phase, home, t0: None, alpha: first.alpha }) {
        return false;
    }
    if SetTimer(Some(hwnd), TIMER, TICK_MS, None) == 0 {
        finish(hwnd, id);
        return false;
    }
    layered(hwnd, true, false);
    if !is_id(hwnd, id) {
        return false;
    }
    set_alpha(hwnd, first.alpha);
    move_to(hwnd, POINT { x: home.x + first.offset.x, y: home.y + first.offset.y });
    is_id(hwnd, id)
}

/// Start fading `hwnd` out, from where an open left off if one is running. True when the
/// fade runs (or already runs): the owner destroys the window on `Tick::Closed`. False when
/// animations are off or the timer could not be made: the owner destroys it now.
///
/// # Safety
///
/// `hwnd` must be a live, shown window of this thread, with no state borrow held.
pub(crate) unsafe fn close(hwnd: HWND) -> bool {
    let current = with_run(hwnd, |s| s.as_ref().map(|s| (s.phase, s.alpha))).flatten();
    if let Some((Phase::Close { .. }, _)) = current {
        return true;
    }
    if !enabled() {
        return false;
    }
    let from = current.map_or(255, |(_, a)| a);
    let id = next_id();
    let run =
        Run { hwnd, id, phase: Phase::Close { from }, home: POINT::default(), t0: Some(Instant::now()), alpha: from };
    if !store(run) {
        return false;
    }
    if SetTimer(Some(hwnd), TIMER, TICK_MS, None) == 0 {
        finish(hwnd, id);
        return false;
    }
    let was_layered = current.is_some();
    layered(hwnd, true, true);
    if !is_id(hwnd, id) {
        return true;
    }
    set_alpha(hwnd, from);
    if !was_layered && is_id(hwnd, id) {
        // The layered bitmap starts empty; fill it before the first frame is composed.
        repaint(hwnd);
    }
    true
}

/// Advance `hwnd`'s animation on its `TIMER`.
///
/// # Safety
///
/// `hwnd` must be a live window of this thread, with no state borrow held.
pub(crate) unsafe fn tick(hwnd: HWND) -> Tick {
    let now = Instant::now();
    let step = with_run(hwnd, |slot| {
        let run = slot.as_mut()?;
        let t0 = *run.t0.get_or_insert(now);
        let f = frame(run.phase, now.duration_since(t0).as_millis() as u64);
        run.alpha = f.alpha;
        let open = matches!(run.phase, Phase::Open { .. });
        let at = POINT { x: run.home.x + f.offset.x, y: run.home.y + f.offset.y };
        Some((run.id, f, open, at))
    })
    .flatten();
    let Some((id, f, open, at)) = step else {
        let _ = KillTimer(Some(hwnd), TIMER);
        return Tick::Idle;
    };
    set_alpha(hwnd, f.alpha);
    if open {
        move_to(hwnd, at);
    }
    if !f.done {
        return Tick::Running;
    }
    // Re-check generation after the synchronous Win32 calls above: a re-entrant close or
    // destroy may have replaced or removed this run under the same timer id.
    if !finish(hwnd, id) {
        return Tick::Idle;
    }
    let _ = KillTimer(Some(hwnd), TIMER);
    if !open {
        return Tick::Closed;
    }
    layered(hwnd, false, false);
    if with_run(hwnd, |_| ()).is_none() && IsWindow(Some(hwnd)).as_bool() {
        repaint(hwnd);
    }
    Tick::Opened
}

/// Forget `hwnd`'s animation; call from `WM_DESTROY`.
///
/// # Safety
///
/// `hwnd` must be the window being destroyed, on this thread.
pub(crate) unsafe fn stop(hwnd: HWND) {
    if with_run(hwnd, Option::take).is_some() {
        let _ = KillTimer(Some(hwnd), TIMER);
    }
}

/// End `hwnd`'s open slide now, at its resting place and full opacity, so the owner can move or
/// resize it. A close fade is left to run. True when a slide was running.
///
/// # Safety
///
/// `hwnd` must be a live window of this thread, with no state borrow held (moving it and
/// changing its style send messages).
pub(crate) unsafe fn settle(hwnd: HWND) -> bool {
    let Some(run) = take_open(hwnd) else { return false };
    let _ = KillTimer(Some(hwnd), TIMER);
    move_to(hwnd, run.home);
    // The move sent messages: a close fade started then owns the layered, click-through styles.
    if !running(hwnd) && IsWindow(Some(hwnd)).as_bool() {
        layered(hwnd, false, false);
    }
    true
}

/// Take `hwnd`'s open slide out of the running animations; a close fade stays.
fn take_open(hwnd: HWND) -> Option<Run> {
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
#[path = "motion_profile.rs"]
mod motion_profile;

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
