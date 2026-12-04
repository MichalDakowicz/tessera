//! Input to a group, window-list or overflow popup: hover, press, wheel and release of a row, and
//! what a released row does. The window procedure in `popup.rs` dispatches here; a grid popup's
//! input is in `popup_grid_input.rs`.

use super::*;

/// Whether clicking a popup row opens a replacement popup (so the current popup stays open for
/// `popup_open` to replace without animation, instead of starting a close fade first).
pub(crate) fn row_reopens_popup(
    overflow: bool,
    has_bar: bool,
    pin_row: bool,
    is_group_pin: bool,
    win_count: usize,
) -> bool {
    if !overflow || !has_bar {
        return false;
    }
    let kind = if pin_row { Kind::Pin(0) } else { Kind::Win(0) };
    button_opens_popup(kind, is_group_pin, win_count)
}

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

/// WM_LBUTTONUP: activate the pressed row if the button came up on it.
///
/// # Safety
///
/// `hwnd` must be the row popup being dispatched, with no STATE borrow held.
pub(crate) unsafe fn released(hwnd: HWND, lparam: LPARAM) {
    let (p, w) = (point(lparam), client_rect(hwnd).right);
    // A window row does what its bar button does (focus, or minimise the foreground
    // window); in the overflow popup it stands for its group and opens it like the group
    // button. A group row launches its item; an overflow pin row does what clicking the
    // pin does. Both reopen anchored to the overflow button.
    let chosen = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let pressed = s.popup_down.take();
        let released = hit_row(&s, p, w);
        let (pin, _) = s.popup?;
        s.popup = Some((pin, released));
        let i = popup_rows::release_row(pressed, released)?;
        let (active, overflow) = (s.popup_prev, s.popup_overflow);
        if !is_list(&s) {
            let t = s.pins.get(pin).and_then(|p| p.items.get(i)).and_then(|it| it.target.clone());
            Some((None, t, None, active, overflow))
        } else if i < s.popup_pins.len() {
            Some((None, None, Some(s.popup_pins[i]), active, overflow))
        } else {
            Some((s.popup_wins.get(i - s.popup_pins.len()).copied(), None, None, active, overflow))
        }
    });
    release_capture(hwnd);
    let Some((win, target, pin_row, active, overflow)) = chosen else {
        let _ = InvalidateRect(Some(hwnd), None, false);
        return;
    };
    let bar = GetWindow(hwnd, GW_OWNER).unwrap_or_default();
    let has_bar = !bar.0.is_null();
    let ws = match win {
        Some(h) if overflow && has_bar => STATE.with(|s| group_hwnds(&s.borrow(), h)),
        _ => vec![],
    };
    let (is_group_pin, pin_wins) = match pin_row.filter(|_| has_bar) {
        Some(i) => with_bar_layout(client_rect(bar), |s, layout| {
            let group = s.pins.get(i).is_some_and(|p| p.target.is_none());
            (group, layout.groups.of_kind(Kind::Pin(i)).len())
        }),
        None => (false, 0),
    };
    let reopens = match (win, pin_row) {
        (Some(_), _) => row_reopens_popup(overflow, has_bar, false, false, ws.len()),
        (_, Some(_)) => row_reopens_popup(overflow, has_bar, true, is_group_pin, pin_wins),
        _ => false,
    };
    if !reopens {
        close_once(hwnd);
    }
    match win {
        Some(_) if overflow && has_bar => click_windows(bar, Kind::Overflow, ws, active),
        Some(h) => toggle(h, active),
        None => {}
    }
    if let Some(i) = pin_row.filter(|_| has_bar) {
        open_pin(bar, i, Kind::Overflow);
    }
    if let Some(t) = target {
        let t = wide(&t);
        ShellExecuteW(None, w!("open"), PCWSTR(t.as_ptr()), None, None, SW_SHOWNORMAL);
    }
    if reopens && STATE.with(|s| s.borrow().popup_hwnd == hwnd) && !is_closing(hwnd) {
        close_once(hwnd);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_reopens_popup_defers_close_only_for_overflow_popup_rows() {
        // Overflow rows that open another popup stay open for ReplaceNow.
        assert!(row_reopens_popup(true, true, true, true, 0), "overflow group pin");
        assert!(row_reopens_popup(true, true, true, false, 2), "overflow multi-window app pin");
        assert!(row_reopens_popup(true, true, false, false, 2), "overflow multi-window group");
        // Overflow rows that launch or toggle close first.
        assert!(!row_reopens_popup(true, true, true, false, 0), "overflow unopened app pin launches");
        assert!(!row_reopens_popup(true, true, true, false, 1), "overflow single-window app pin toggles");
        assert!(!row_reopens_popup(true, true, false, false, 0), "overflow empty group");
        assert!(!row_reopens_popup(true, true, false, false, 1), "overflow single-window group toggles");
        // Non-overflow popups or popups without an owner bar always close first.
        assert!(!row_reopens_popup(false, true, true, true, 2));
        assert!(!row_reopens_popup(false, true, false, false, 2));
        assert!(!row_reopens_popup(true, false, true, true, 2));
        assert!(!row_reopens_popup(true, false, false, false, 2));
    }
}
