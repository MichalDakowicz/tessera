//! Putting a prepared popup on screen, and retiring the one it replaces only after the new one
//! has been painted and composed, so a swap never leaves a frame with no popup.

use super::*;
use windows::Win32::Graphics::Dwm::{DwmFlush, DwmSetWindowAttribute, DWMWA_CLOAK};
use windows::Win32::Graphics::Gdi::{RedrawWindow, RDW_ALLCHILDREN, RDW_FRAME, RDW_INVALIDATE, RDW_UPDATENOW};

/// One step of putting a popup on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// Start the open slide on the still hidden window.
    Slide,
    /// Show and activate.
    Show,
    /// Keep the window off screen while it gets its first frame.
    Cloak,
    /// Show above the old popup without activating, so the old one does not start closing.
    ShowInactive,
    /// Paint now, not on the next turn of the message loop.
    Paint,
    Uncloak,
    /// Wait for DWM to compose the new popup.
    Flush,
    /// Destroy the replaced popup.
    Retire,
    /// Take the foreground, for the wheel and Escape.
    Activate,
}

/// The steps for a fresh open, or (`replacing`) for a swap from an open popup, in order.
pub(crate) fn steps(replacing: bool) -> &'static [Step] {
    use Step::*;
    if replacing {
        &[Cloak, ShowInactive, Paint, Uncloak, Flush, Retire, Activate]
    } else {
        &[Slide, Show, Activate]
    }
}

/// A popup that STATE no longer names but that is still on screen. Dropping it destroys it, so
/// every way out of the open path takes it down. Drop it with no STATE borrow held.
pub(crate) struct Retired(HWND);

impl Retired {
    /// `hwnd` must be a live popup of this thread.
    pub(crate) fn new(hwnd: HWND) -> Retired {
        Retired(hwnd)
    }
}

impl Drop for Retired {
    fn drop(&mut self) {
        // SAFETY: the handle was the open popup when it was retired; `retire` accepts a window
        // that has gone since.
        unsafe { popup::retire(self.0) }
    }
}

/// # Safety
///
/// `hwnd` must be a live top-level window of this thread.
unsafe fn cloak(hwnd: HWND, on: bool) {
    let v = BOOL::from(on);
    // SAFETY: `v` is a live BOOL of the size passed. A refusal only loses the hidden first paint.
    let _ = DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, std::ptr::from_ref(&v).cast(), size_of::<BOOL>() as u32);
}

/// Put the placed, still hidden popup `p` on screen. `retired` is the popup it replaces, if any.
/// Stops as soon as `p` is no longer the open popup.
///
/// # Safety
///
/// `p` must be a live popup of this thread, already named by STATE, with no STATE borrow held.
pub(crate) unsafe fn present(p: HWND, edge: tessera_core::Edge, mut retired: Option<Retired>) {
    for &step in steps(retired.is_some()) {
        // The calls below send messages; go on only with a popup that is still the open one.
        if STATE.with(|s| s.borrow().popup_hwnd != p) || popup::is_closing(p) {
            return;
        }
        match step {
            Step::Slide => {
                let travel = STATE.with(|s| popover::animation::travel_px(s.borrow().dpi));
                popover::motion::open(p, edge, travel);
            }
            Step::Show => {
                let _ = ShowWindow(p, SW_SHOW);
            }
            Step::Cloak => cloak(p, true),
            Step::ShowInactive => {
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
                let _ = SetWindowPos(p, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            }
            Step::Paint => {
                let flags = RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW;
                let _ = RedrawWindow(Some(p), None, None, flags);
            }
            Step::Uncloak => cloak(p, false),
            Step::Flush => {
                let _ = DwmFlush();
            }
            Step::Retire => drop(retired.take()),
            Step::Activate => {
                let _ = SetForegroundWindow(p);
            }
        }
    }
}
