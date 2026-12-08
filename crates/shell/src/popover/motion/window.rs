//! Window-style steps of a popover animation: layered style, constant alpha, move, repaint.

use windows::Win32::Foundation::{COLORREF, HWND, POINT};
use windows::Win32::Graphics::Gdi::{RedrawWindow, RDW_ALLCHILDREN, RDW_FRAME, RDW_INVALIDATE, RDW_UPDATENOW};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Make `hwnd` layered (plus click-through), or plain again.
///
/// # Safety
///
/// `hwnd` must be a live window of this thread, with no state borrow held: the style change
/// sends `WM_STYLECHANGING` and `WM_STYLECHANGED`.
pub(super) unsafe fn layered(hwnd: HWND, on: bool, through: bool) {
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
pub(super) unsafe fn set_alpha(hwnd: HWND, alpha: u8) {
    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
}

/// # Safety
///
/// `hwnd` must be a live window of this thread, with no state borrow held (it sends
/// `WM_WINDOWPOSCHANGED`).
pub(super) unsafe fn move_to(hwnd: HWND, p: POINT) {
    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE;
    let _ = SetWindowPos(hwnd, None, p.x, p.y, 0, 0, flags);
}

/// Repaint `hwnd` now, after its layered style changed. Our popovers paint into a double
/// buffer, so this shows no partial frame.
///
/// # Safety
///
/// `hwnd` must be a live window of this thread, with no state borrow held (it sends `WM_PAINT`).
pub(super) unsafe fn repaint(hwnd: HWND) {
    let _ = RedrawWindow(Some(hwnd), None, None, RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW);
}
