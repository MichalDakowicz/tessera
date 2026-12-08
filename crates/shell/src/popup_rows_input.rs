//! Input to a group, window-list or overflow popup: hover, press and wheel of a row. The window
//! procedure in `popup.rs` dispatches here; what a released row does is in `release.rs`, and a
//! grid popup's input is in `popup_grid_input.rs`.

use super::*;

mod release;
pub(crate) use release::released;

/// The row under client point `p` in a popup `w` wide.
pub(crate) fn hit_row(s: &State, p: POINT, w: i32) -> Option<usize> {
    let (Some((pin, _)), Some(rows)) = (s.popup, s.popup_look.as_ref().map(|l| l.rows)) else { return None };
    rows.hit(s.popup_view, p, w, popup_len(s, pin))
}

/// Set the hovered row from client point `p` in a popup `w` wide; true when it changed.
pub(crate) fn hover_at(s: &mut State, p: POINT, w: i32) -> bool {
    let Some((pin, old)) = s.popup else { return false };
    let new = hit_row(s, p, w);
    s.popup = Some((pin, new));
    old != new
}

/// WM_MOUSEMOVE: hover follows the pointer; a press that ended outside clears.
///
/// # Safety
///
/// `hwnd` must be the row popup being dispatched, with no STATE borrow held.
pub(crate) unsafe fn moved(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
    let (p, w) = (point(lparam), client_rect(hwnd).right);
    // MK_LBUTTON: the left button is still held.
    let down = wparam.0 & 1 != 0;
    if STATE.with(|s| {
        let mut s = s.borrow_mut();
        // The press ended outside the popup: no row stays pressed.
        let released = !down && s.popup_down.take().is_some();
        hover_at(&mut s, p, w) || released
    }) {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

/// WM_LBUTTONDOWN: the row under the pointer is pressed and captures the mouse.
///
/// # Safety
///
/// `hwnd` must be the row popup being dispatched, with no STATE borrow held.
pub(crate) unsafe fn pressed(hwnd: HWND, lparam: LPARAM) {
    let (p, w) = (point(lparam), client_rect(hwnd).right);
    let row = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let row = hit_row(&s, p, w);
        if let Some((pin, _)) = s.popup {
            s.popup = Some((pin, row));
        }
        s.popup_down = row;
        row
    });
    if row.is_some() {
        SetCapture(hwnd);
    }
    let _ = InvalidateRect(Some(hwnd), None, false);
}

/// WM_MOUSEWHEEL: scroll the rows, then hover the one under the pointer.
///
/// # Safety
///
/// `hwnd` must be the row popup being dispatched, with no STATE borrow held.
pub(crate) unsafe fn wheel(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
    // The wheel point is in screen coordinates.
    let mut p = point(lparam);
    let _ = ScreenToClient(hwnd, &mut p);
    let w = client_rect(hwnd).right;
    let delta = (wparam.0 >> 16) as u16 as i16 as i32;
    let changed = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let Some((pin, _)) = s.popup else { return false };
        let (old, len) = (s.popup_view, popup_len(&s, pin));
        s.popup_view = old.wheel(delta, len);
        let moved = s.popup_view.top != old.top;
        hover_at(&mut s, p, w) || moved
    });
    if changed {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

/// WM_CAPTURECHANGED: no row stays pressed.
///
/// # Safety
///
/// `hwnd` must be the row popup being dispatched, with no STATE borrow held.
pub(crate) unsafe fn capture_lost(hwnd: HWND) {
    let changed = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.popup_hwnd == hwnd && s.popup_down.take().is_some()
    });
    if changed {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}
