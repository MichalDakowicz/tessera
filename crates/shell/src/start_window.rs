//! Start menu window procedure and actions for keys, mouse, results and teardown.

use super::start_keys::move_selection;
use super::start_search::search;
use super::*;

unsafe fn recompute(hwnd: HWND, reset_selection: bool) {
    let Some(edit) = menu_edit(hwnd) else { return };
    let q = edit_text(edit);
    let c = client_rect(hwnd);
    let rows = STATE.with(|s| max_rows(&c, &metrics(&s.borrow())));
    START.with(|st| {
        let mut st = st.borrow_mut();
        let Some(st) = st.as_mut().filter(|st| st.win == hwnd) else { return };
        let selected = st.sel.and_then(|i| st.results.get(i).copied());
        st.results = search(&st.index, &q, st.sort, rows);
        if !q.is_empty() {
            let kept = st.results.iter().position(|&i| Some(i) == selected);
            st.sel = result_sel(st.sel, kept, st.results.len(), reset_selection);
        } else if reset_selection {
            st.sel = None;
        }
        if !q.is_empty() || reset_selection {
            st.hover = None;
        }
        if reset_selection {
            st.foot_sel = None;
            st.keyed = false;
        }
    });
    if reset_selection {
        if start_edit::wanted() {
            let _ = InvalidateRect(Some(edit), None, false);
        }
        // The text may have crossed empty, so the hint may have to appear or go.
        start_edit::sync_hint(edit);
    }
    let _ = InvalidateRect(Some(hwnd), None, false);
}

/// The selection in fresh results. It starts on the first row; only a row the keyboard moved
/// to further down follows its item (`kept`) when a scan batch reorders the list. Following
/// the first row too let a better match arriving later push the selection to row 2.
fn result_sel(old: Option<usize>, kept: Option<usize>, len: usize, reset: bool) -> Option<usize> {
    let moved = !reset && old.is_some_and(|i| i > 0);
    (len > 0).then(|| kept.filter(|_| moved).unwrap_or(0))
}

unsafe fn open_path(path: &str) {
    let t = wide(path);
    // SAFETY: the string is terminated and stays live across the call, with no state borrow held.
    ShellExecuteW(None, w!("open"), PCWSTR(t.as_ptr()), None, None, SW_SHOWNORMAL);
}

/// Launch item `i` of the current view and close the menu. Items off screen (scrolled away or
/// under the footer) are never launched.
unsafe fn activate(hwnd: HWND, i: usize) {
    let Some(edit) = menu_edit(hwnd) else { return };
    let searching = is_searching(edit);
    let c = client_rect(hwnd);
    let m = STATE.with(|s| metrics(&s.borrow()));
    let raw_top = START.with(|st| st.borrow().as_ref().map_or(0, |st| st.top));
    let len = if searching {
        START.with(|st| st.borrow().as_ref().map_or(0, |st| st.results.len()))
    } else {
        STATE.with(|s| s.borrow().start_tiles.len())
    };
    let top = tile_top(raw_top, len, &c, &m);
    if !view(searching, len, top, &c, &m).contains(&i) {
        return;
    }
    let path = if searching {
        START.with(|st| {
            let st = st.borrow();
            let st = st.as_ref().filter(|st| st.win == hwnd)?;
            st.results.get(i).map(|&r| st.index[r].path.clone())
        })
    } else {
        STATE.with(|s| s.borrow().start_tiles.get(i).and_then(|t| t.target.clone()))
    };
    if let Some(p) = path {
        open_path(&p);
        dismiss(hwnd, focus::Close::Launch);
    }
}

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
        if p.y >= footer_rect(&c, &m).top {
            return None;
        }
        START.with(|st| {
            let st = st.borrow();
            let st = st.as_ref()?;
            let len = item_count(st, &s, searching);
            let top = tile_top(st.top, len, &c, &m);
            let mut items = view(searching, len, top, &c, &m);
            items.find(|&i| contains(&item_rect(i, searching, top, &c, &m), p))
        })
    })
}

/// Scroll the pinned tiles by the wheel delta in `wparam`, then hover the tile now under the
/// cursor (`lparam`, screen coordinates). Search results do not scroll.
unsafe fn scroll(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
    if menu_edit(hwnd).is_none_or(is_searching) {
        return;
    }
    let delta = (wparam.0 >> 16) as u16 as i16 as i32;
    let c = client_rect(hwnd);
    let (len, m) = STATE.with(|s| {
        let s = s.borrow();
        (s.start_tiles.len(), metrics(&s))
    });
    let (cols, rows) = (tile_cols(&c, &m), tile_rows(&c, &m));
    let moved = START.with(|st| {
        let mut st = st.borrow_mut();
        let Some(st) = st.as_mut().filter(|st| st.win == hwnd) else { return false };
        let old = tile_top(st.top, len, &c, &m);
        (st.top, st.wheel) = start_scroll::wheel(st.top, st.wheel, delta, len, cols, rows);
        st.top != old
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
    match msg {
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
            start_icons::load_tiles(hwnd);
            LRESULT(0)
        }
        WM_START_FILES => {
            // The worker may have posted both batches before this notice is dispatched.
            let (got, picture) = START.with(|st| {
                let mut st = st.borrow_mut();
                let Some(st) = st.as_mut().filter(|st| st.win == hwnd && !st.closing) else { return (false, None) };
                let (mut got, mut picture) = (false, None);
                for batch in start_scan::drain(&st.scan) {
                    if batch.picture.is_some() {
                        picture = batch.picture;
                        continue;
                    }
                    got = true;
                    st.index.extend(batch.entries);
                    st.scanning = !batch.done;
                }
                (got, picture)
            });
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

#[cfg(test)]
mod tests {
    use super::result_sel;

    #[test]
    fn new_query_selects_the_first_result() {
        assert_eq!(result_sel(Some(3), Some(2), 5, true), Some(0));
        assert_eq!(result_sel(None, None, 5, true), Some(0));
        assert_eq!(result_sel(Some(1), None, 0, true), None);
    }

    /// A scan batch inserts a better match above the selected first row: it stays on top.
    #[test]
    fn scan_batch_keeps_the_top_row_selected() {
        assert_eq!(result_sel(Some(0), Some(1), 4, false), Some(0));
        assert_eq!(result_sel(None, None, 4, false), Some(0));
    }

    /// A row the keyboard moved to follows its item, or falls back to the top when it is gone.
    #[test]
    fn moved_selection_follows_its_item() {
        assert_eq!(result_sel(Some(2), Some(3), 5, false), Some(3));
        assert_eq!(result_sel(Some(2), None, 5, false), Some(0));
        assert_eq!(result_sel(Some(2), None, 0, false), None);
    }
}
