//! Start menu window procedure: keys, mouse, scan notices and teardown. Recomputing results and
//! acting on an item are in `start_activate`.

use super::start_activate::{activate, recompute};
use super::start_keys::move_selection;
use super::*;

/// A click in the search field outside the edit control (its padding) focuses the edit and puts the
/// caret at the end, as a click on the control itself would.
unsafe fn focus_field(hwnd: HWND, lparam: LPARAM) {
    let p = point(lparam);
    let c = client_rect(hwnd);
    let field = STATE.with(|s| field_rect(&c, &metrics(&s.borrow())));
    let edit = menu_edit(hwnd);
    if let Some(edit) = edit.filter(|_| contains(&field, p)) {
        // No borrow is held: SetFocus and SendMessage can run other window procedures.
        let _ = SetFocus(Some(edit));
        let n = GetWindowTextLengthW(edit).max(0) as usize;
        SendMessageW(edit, EM_SETSEL, Some(WPARAM(n)), Some(LPARAM(n as isize)));
    }
}

/// The item on screen under client point `p`; never one in the footer strip.
unsafe fn hit(hwnd: HWND, p: POINT) -> Option<usize> {
    let searching = is_searching(menu_edit(hwnd)?);
    let c = client_rect(hwnd);
    STATE.with(|s| {
        let s = s.borrow();
        let m = metrics(&s);
        START.with(|st| {
            let st = st.borrow();
            let st = st.as_ref()?;
            if searching {
                return rows_view(st.results.len(), &c, &m).find(|&i| contains(&row_rect(i, &c, &m), p));
            }
            let h = start_home::of(st, s.start_tiles.len(), &c, &m);
            h.hit(p, st.scroll.clamp(0, h.max_scroll()), &st.all)
        })
    })
}

/// Scroll the home view by the wheel delta in `wparam`, a tile row per notch, then hover the
/// item now under the cursor (`lparam`, screen coordinates). Search results do not scroll.
unsafe fn scroll(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
    if menu_edit(hwnd).is_none_or(is_searching) {
        return;
    }
    let delta = (wparam.0 >> 16) as u16 as i16 as i32;
    let c = client_rect(hwnd);
    let moved = STATE.with(|s| {
        let s = s.borrow();
        let m = metrics(&s);
        START.with(|st| {
            let mut st = st.borrow_mut();
            let Some(st) = st.as_mut().filter(|st| st.win == hwnd) else { return false };
            let h = start_home::of(st, s.start_tiles.len(), &c, &m);
            let old = st.scroll.clamp(0, h.max_scroll());
            (st.scroll, st.wheel) = start_scroll::wheel(old, st.wheel, delta, m.tile_h, h.max_scroll());
            st.scroll != old
        })
    });
    if moved {
        let mut p = point(lparam);
        let _ = ScreenToClient(hwnd, &mut p);
        let h = hit(hwnd, p);
        START.with(|st| {
            if let Some(st) = st.borrow_mut().as_mut() {
                st.hover = h;
            }
        });
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

pub(super) unsafe extern "system" fn start_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // Closing or fading out: the menu is click-through and takes no more keys or mouse input.
    let input = matches!(msg, WM_START_KEY | WM_MOUSEFIRST..=WM_MOUSELAST);
    if input && is_closing(hwnd) {
        return LRESULT(0);
    }
    match msg {
        WM_TIMER if wparam.0 == popover::motion::TIMER => {
            if popover::motion::tick(hwnd) == popover::motion::Tick::Closed {
                // SAFETY: the fade of this thread's menu ended; no borrow is held.
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            start_paint::paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_COMMAND if (wparam.0 >> 16) == EN_CHANGE => {
            recompute(hwnd, true);
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut c_void);
            let look = START.with(|st| st.borrow().as_ref().map(|st| (st.look.st.c, st.look.brush)));
            let Some((k, brush)) = look else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
            SetTextColor(hdc, rgb(k.text));
            SetBkColor(hdc, rgb(k.field));
            LRESULT(brush.0 as isize)
        }
        WM_START_KEY => {
            tooltip::hide();
            match VIRTUAL_KEY(wparam.0 as u16) {
                VK_ESCAPE => dismiss(hwnd, focus::Close::Cancel),
                VK_RETURN => {
                    // The footer selection as shown: the gear when a reload hid a selected account.
                    let foot = start_keys::foot_sel();
                    let sel = START.with(|st| st.borrow().as_ref().and_then(|s| s.sel));
                    match (foot, sel) {
                        (Some(f), _) => start_footer::activate(hwnd, f),
                        (None, Some(i)) => activate(hwnd, i),
                        _ => {}
                    }
                }
                key @ (VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_TAB) => move_selection(hwnd, key),
                _ => {}
            }
            LRESULT(0)
        }
        WM_START_ICONS => {
            start_icon_load::load_tiles(hwnd);
            LRESULT(0)
        }
        WM_START_FILES => {
            // The worker may have posted every batch before this notice is dispatched.
            let (got, picture) = start_take::take(hwnd);
            if let Some(bytes) = picture {
                start_user::set_picture(hwnd, &bytes);
            }
            if got {
                recompute(hwnd, false);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            start_footer::on_move(hwnd, lparam);
            let h = hit(hwnd, point(lparam));
            let changed = START.with(|st| {
                let mut st = st.borrow_mut();
                st.as_mut().is_some_and(|st| {
                    let c = st.hover != h;
                    st.hover = h;
                    c
                })
            });
            if changed {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSEHOVER => {
            start_tip::hovered(hwnd);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            start_tip::left(hwnd);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            scroll(hwnd, wparam, lparam);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            tooltip::hide();
            focus_field(hwnd, lparam);
            start_footer::on_down(hwnd, lparam);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let press = start_footer::end_press(hwnd);
            match release(press, start_footer::at(hwnd, lparam), hit(hwnd, point(lparam))) {
                Release::Foot(f) => start_footer::activate(hwnd, f),
                Release::Item(i) => activate(hwnd, i),
                Release::Nothing => {}
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            start_footer::cancel_press(hwnd);
            LRESULT(0)
        }
        WM_CANCELMODE => {
            start_footer::cancel_press(hwnd);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        // Losing focus (click elsewhere) dismisses the menu.
        // Not while it is being brought forward, and a loss right after opening that the user
        // did not cause is taken back once (see `start_fg`).
        WM_ACTIVATE if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE => {
            let bar = GetWindow(hwnd, GW_OWNER).unwrap_or_default();
            let taker = focus::taker(hwnd, lparam, bar);
            let act = start_fg::inactive(hwnd, taker);
            let posted = act == start_fg::Inactive::Reclaim
                && PostMessageW(Some(hwnd), WM_START_RECLAIM, WPARAM(0), LPARAM(0)).is_ok();
            if let Some(why) = start_fg::inactive_close(act, taker, posted) {
                dismiss(hwnd, why);
            }
            LRESULT(0)
        }
        WM_START_RECLAIM => {
            if let Some(edit) = menu_edit(hwnd) {
                let outcome = start_fg::reclaim(hwnd, edit);
                if outcome != start_fg::ReclaimOutcome::Kept {
                    let bar = GetWindow(hwnd, GW_OWNER).unwrap_or_default();
                    let taker = focus::taker(hwnd, LPARAM(0), bar);
                    if let Some(why) = start_fg::reclaim_close(outcome, taker) {
                        dismiss(hwnd, why);
                    }
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            popover::motion::stop(hwnd);
            tooltip::hide();
            let closed = START.with(|st| st.borrow_mut().take_if(|st| st.win == hwnd));
            if let Some(st) = closed {
                start_scan::cancel(&st.scan, &st.cancel);
                start_edit::exit();
                surface::release(surface::Slot::Start);
                drop(st.icons);
                logo::clear_cache();
                // The edit is destroyed after this; let it drop the style's font first.
                SendMessageW(st.edit, WM_SETFONT, None, Some(LPARAM(0)));
                // The look's fonts and brush are freed with it.
                drop(st.look);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
