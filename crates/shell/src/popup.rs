//! Group and window-list popup: state, hover and window procedure. Opening is in
//! `popup_open.rs`, painting in `popup_paint.rs`, row maths in `popup_rows.rs`, the resolved
//! style and class registration in `popup_look.rs`. A grid popup shares this window procedure;
//! the rest of it is in the `popup_grid*.rs` modules.

use super::*;

pub(crate) const POPUP_CLASS: PCWSTR = w!("TesseraPopup");

thread_local! {
    /// Escape hands focus back before destroying the popup, which can reenter WM_ACTIVATE.
    static CLOSING: std::cell::Cell<HWND> = const { std::cell::Cell::new(HWND(std::ptr::null_mut())) };
}

/// Claim the close of `hwnd`: true for the first caller only, until the window is destroyed.
fn claim_close(hwnd: HWND) -> bool {
    CLOSING.replace(hwnd) != hwnd
}

/// Whether `hwnd` has already started closing (including during its close fade).
pub(crate) fn is_closing(hwnd: HWND) -> bool {
    !hwnd.0.is_null() && (CLOSING.get() == hwnd || popover::motion::closing(hwnd))
}

/// Release only this popup's capture, with no STATE borrow held: this sends WM_CAPTURECHANGED.
pub(crate) unsafe fn release_capture(hwnd: HWND) {
    if GetCapture() == hwnd {
        let _ = ReleaseCapture();
    }
}

/// Close `hwnd` unless another path already does: fade it out, or destroy it at once when
/// animations are off. Call with no STATE borrow held.
pub(crate) unsafe fn close_once(hwnd: HWND) {
    release_capture(hwnd);
    if claim_close(hwnd) {
        // A pending icon wake must not outlive the start of the close.
        popup_grid_load::stop(hwnd);
        if !popover::motion::close(hwnd) {
            let _ = DestroyWindow(hwnd);
        }
    }
}

/// Cancel the open popup and return focus before closing it.
///
/// # Safety
/// `hwnd` must be the popup on this UI thread; no STATE borrow may be held.
pub(crate) unsafe fn cancel(hwnd: HWND) {
    if hwnd.0.is_null() {
        return;
    }
    release_capture(hwnd);
    if claim_close(hwnd) {
        popup_grid_load::stop(hwnd);
        let prev = STATE.with(|s| std::mem::take(&mut s.borrow_mut().popup_focus));
        focus::hand_back(prev, focus::Close::Cancel);
        // Handing focus back pumps messages, which may have destroyed the popup.
        if IsWindow(Some(hwnd)).as_bool() && !popover::motion::close(hwnd) {
            let _ = DestroyWindow(hwnd);
        }
    }
}

/// Repaint the open popup, if any (after a colour change).
pub(crate) unsafe fn repaint() {
    let h = STATE.with(|s| s.borrow().popup_hwnd);
    if !h.0.is_null() {
        let _ = InvalidateRect(Some(h), None, false);
    }
}

/// Close the open popup, if any, at once: a new popup, a reload or a geometry change replaces
/// it, so it does not fade (one fading out goes now too). `DestroyWindow` pumps messages, so
/// call it with no STATE borrow held.
pub(crate) unsafe fn close() {
    let h = STATE.with(|s| s.borrow().popup_hwnd);
    if !h.0.is_null() && (claim_close(h) || popover::motion::closing(h)) {
        release_capture(h);
        let _ = DestroyWindow(h);
    }
}

/// Destroy a popup that a replacement has taken over from (STATE no longer names it). Claimed
/// first, so losing activation on the way out does not start a close fade. Call with no STATE
/// borrow held.
pub(crate) unsafe fn retire(hwnd: HWND) {
    if IsWindow(Some(hwnd)).as_bool() && (claim_close(hwnd) || popover::motion::closing(hwnd)) {
        release_capture(hwnd);
        let _ = DestroyWindow(hwnd);
    }
}

/// Whether `hwnd` is no longer the popup STATE describes: a replacement has taken over.
pub(crate) fn superseded(hwnd: HWND) -> bool {
    STATE.with(|s| s.borrow().popup_hwnd != hwnd)
}

/// The popup lists pins and windows (window list or overflow) rather than a group's items.
pub(crate) fn is_list(s: &State) -> bool {
    !s.popup_wins.is_empty() || !s.popup_pins.is_empty()
}

/// Rows in the open popup: a group's items, or the listed pins and windows.
pub(crate) fn popup_len(s: &State, pin: usize) -> usize {
    if is_list(s) {
        s.popup_pins.len() + s.popup_wins.len()
    } else {
        s.pins.get(pin).map_or(0, |p| p.items.len())
    }
}

/// Whether clicking a popup row opens a replacement popup (so the current popup stays open for
/// `popup_open` to replace without animation, instead of starting a close fade first).
fn row_reopens_popup(overflow: bool, has_bar: bool, pin_row: bool, is_group_pin: bool, win_count: usize) -> bool {
    if !overflow || !has_bar {
        return false;
    }
    let kind = if pin_row { Kind::Pin(0) } else { Kind::Win(0) };
    button_opens_popup(kind, is_group_pin, win_count)
}

/// The row under client point `p` in a popup `w` wide.
fn hit_row(s: &State, p: POINT, w: i32) -> Option<usize> {
    let (Some((pin, _)), Some(rows)) = (s.popup, s.popup_look.as_ref().map(|l| l.rows)) else { return None };
    rows.hit(s.popup_view, p, w, popup_len(s, pin))
}

/// Set the hovered row from client point `p` in a popup `w` wide; true when it changed.
fn hover_at(s: &mut State, p: POINT, w: i32) -> bool {
    let Some((pin, old)) = s.popup else { return false };
    let new = hit_row(s, p, w);
    s.popup = Some((pin, new));
    old != new
}

/// Forget the open popup, but only if `hwnd` is it: a stale popup being destroyed must not
/// wipe the state of the one that replaced it. A null `hwnd` (the popup was never created)
/// always clears.
pub(crate) fn clear_popup_state(hwnd: HWND) {
    let imgs = STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.popup_hwnd != hwnd && !hwnd.0.is_null() {
            return None;
        }
        s.popup = None;
        s.popup_hwnd = HWND::default();
        s.popup_prev = HWND::default();
        s.popup_focus = focus::Saved::NONE;
        s.popup_view = Default::default();
        s.popup_wins = Vec::new();
        s.popup_pins = Vec::new();
        s.popup_overflow = false;
        s.popup_down = None;
        Some((std::mem::take(&mut s.popup_imgs), s.popup_grid.take(), s.popup_look.take()))
    });
    // Only the current popup owns the cached frame; a stale one must leave the new one's alone.
    // Its fonts go with the images and tiles, after the borrow ends and outside any paint.
    if imgs.is_some() {
        surface::release(surface::Slot::Popup);
    }
    drop(imgs);
}

pub(crate) unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // Fading out: click-through, and no more keys or wheel. A replaced popup that is still on
    // screen takes none either: STATE now describes its replacement.
    let input = matches!(msg, WM_KEYDOWN | WM_MOUSEFIRST..=WM_MOUSELAST);
    if input && (popover::motion::closing(hwnd) || superseded(hwnd)) {
        return LRESULT(0);
    }
    if let Some(done) = popup_grid_input::handle(hwnd, msg, wparam, lparam) {
        return done;
    }
    match msg {
        // The next icon lookup, once input and paints have been handled.
        WM_TIMER if wparam.0 == popup_grid_load::TIMER => {
            let _ = KillTimer(Some(hwnd), popup_grid_load::TIMER);
            popup_grid_load::load_next(hwnd);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == popover::motion::TIMER => {
            match popover::motion::tick(hwnd) {
                popover::motion::Tick::Closed => {
                    let _ = DestroyWindow(hwnd);
                }
                // A grid popup leaves its icons until the slide has ended.
                popover::motion::Tick::Opened => popup_grid_load::load_next(hwnd),
                _ => {}
            }
            LRESULT(0)
        }
        popup_grid_load::WM_GRID_ICONS => {
            popup_grid_load::load_next(hwnd);
            LRESULT(0)
        }
        WM_PAINT => {
            paint_popup(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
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
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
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
            LRESULT(0)
        }
        WM_MOUSEWHEEL if STATE.with(|s| s.borrow().popup_grid.is_some()) => {
            popup_grid::wheel(hwnd, (wparam.0 >> 16) as u16 as i16);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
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
            LRESULT(0)
        }
        WM_LBUTTONUP => {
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
                return LRESULT(0);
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
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            let changed = STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.popup_hwnd == hwnd && s.popup_down.take().is_some()
            });
            if changed {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => {
            // A tile's tip must not outlive the popup's close fade.
            tooltip::hide();
            cancel(hwnd);
            LRESULT(0)
        }
        // Losing focus (click elsewhere) dismisses the popup.
        WM_ACTIVATE if (wparam.0 & 0xFFFF) == 0 => {
            close_once(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            release_capture(hwnd);
            // A tile's tip belongs to the popup.
            tooltip::hide();
            popover::motion::stop(hwnd);
            if CLOSING.get() == hwnd {
                CLOSING.set(HWND::default());
            }
            clear_popup_state(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_close_path_claims_a_popup() {
        let a = HWND(0x10 as *mut c_void);
        let b = HWND(0x20 as *mut c_void);
        assert!(claim_close(a));
        assert!(!claim_close(a), "a reentrant path must not destroy it again");
        assert!(claim_close(b), "a newer popup is its own close");
        CLOSING.set(HWND::default());
    }

    #[test]
    fn is_closing_tracks_claimed_and_fading_popups_only() {
        let a = HWND(0x10 as *mut c_void);
        let b = HWND(0x20 as *mut c_void);
        CLOSING.set(HWND::default());
        assert!(!is_closing(HWND::default()));
        assert!(!is_closing(a));
        {
            let _opening = popover::motion::TestRun::open(a);
            assert!(!is_closing(a), "an open slide is not a close");
        }
        {
            let _fading = popover::motion::TestRun::close(a);
            assert!(is_closing(a), "a close fade marks the popup closing");
            assert!(!is_closing(b));
        }
        assert!(!is_closing(a));
        assert!(claim_close(a));
        assert!(is_closing(a));
        assert!(!is_closing(b));
        CLOSING.set(HWND::default());
    }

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
