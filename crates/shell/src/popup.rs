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
        // A pending icon wake and a tile's tip must not outlive the start of the close fade.
        popup_grid_load::stop(hwnd);
        tooltip::hide();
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
        tooltip::hide();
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

/// The popup lists grids, pins and windows (window list or overflow) rather than a group's items.
pub(crate) fn is_list(s: &State) -> bool {
    !s.popup_wins.is_empty() || !s.popup_pins.is_empty() || !s.popup_grids.is_empty()
}

/// Rows in the open popup: a group's items, or the listed grids, pins and windows.
pub(crate) fn popup_len(s: &State, pin: usize) -> usize {
    if is_list(s) {
        s.popup_grids.len() + s.popup_pins.len() + s.popup_wins.len()
    } else {
        s.pins.get(pin).map_or(0, |p| p.items.len())
    }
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
        s.popup_kind = None;
        s.popup_focus = focus::Saved::NONE;
        s.popup_view = Default::default();
        s.popup_wins = Vec::new();
        s.popup_pins = Vec::new();
        s.popup_grids = popup_more::Grids::NONE;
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
        WM_MOUSEWHEEL if STATE.with(|s| s.borrow().popup_grid.is_some()) => {
            popup_grid::wheel(hwnd, (wparam.0 >> 16) as u16 as i16);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            popup_rows_input::moved(hwnd, wparam, lparam);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            popup_rows_input::pressed(hwnd, lparam);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            popup_rows_input::wheel(hwnd, wparam, lparam);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            popup_rows_input::released(hwnd, lparam);
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            popup_rows_input::capture_lost(hwnd);
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => {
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
}
