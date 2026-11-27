//! Start menu window procedures: the menu wndproc (keys, mouse, results, teardown) and the
//! search box subclass, plus the actions they trigger (recompute, launch, hit testing).

use super::start_keys::move_selection;
use super::start_search::search;
use super::*;
use windows::Win32::UI::Shell::DefSubclassProc;

pub(super) unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    parent: usize,
) -> LRESULT {
    let parent = HWND(parent as *mut c_void);
    match msg {
        WM_PAINT if start_edit::wanted() => {
            start_edit::paint(hwnd);
            return LRESULT(0);
        }
        WM_PAINT => return start_edit::paint_opaque(hwnd, wparam, lparam),
        WM_IME_STARTCOMPOSITION => start_edit::set_composing(hwnd, true),
        WM_IME_ENDCOMPOSITION => start_edit::set_composing(hwnd, false),
        WM_KEYDOWN => {
            let key = VIRTUAL_KEY(wparam.0 as u16);
            match key {
                VK_TAB => return LRESULT(0),
                VK_UP | VK_DOWN | VK_RETURN | VK_ESCAPE => {}
                VK_LEFT | VK_RIGHT if !is_searching(hwnd) => {}
                _ => return redraw_edit(hwnd, msg, wparam, lparam),
            }
            // No state borrow is held while forwarding the key to the parent.
            SendMessageW(parent, WM_START_KEY, Some(wparam), None);
            return LRESULT(0);
        }
        // TranslateMessage also queues WM_CHAR for these keys.
        WM_CHAR if matches!(wparam.0, 0x09 | 0x0D | 0x1B) => return LRESULT(0),
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, Some(edit_proc), 1);
        }
        _ => {}
    }
    redraw_edit(hwnd, msg, wparam, lparam)
}

unsafe fn redraw_edit(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: called by the live edit subclass with the original message parameters.
    let r = DefSubclassProc(hwnd, msg, wparam, lparam);
    // The control draws typing, selection, focus and scrolling itself, outside WM_PAINT, which
    // leaves alpha 0 on the alpha path. Repaint through our own paint right away.
    if start_edit::redraws(msg, wparam) && start_edit::wanted() {
        let _ = RedrawWindow(Some(hwnd), None, None, RDW_INVALIDATE | RDW_UPDATENOW);
    }
    r
}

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
            st.sel = st.results.iter().position(|&i| !reset_selection && Some(i) == selected);
            if st.sel.is_none() && !st.results.is_empty() {
                st.sel = Some(0);
            }
        } else if reset_selection {
            st.sel = None;
        }
        if !q.is_empty() || reset_selection {
            st.hover = None;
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

unsafe fn open_path(path: &str) {
    let t = wide(path);
    // SAFETY: the string is terminated and stays live across the call, with no state borrow held.
    ShellExecuteW(None, w!("open"), PCWSTR(t.as_ptr()), None, None, SW_SHOWNORMAL);
}

/// Launch item `i` of the current view and close the menu.
unsafe fn activate(hwnd: HWND, i: usize) {
    let Some(edit) = menu_edit(hwnd) else { return };
    let path = if is_searching(edit) {
        START.with(|st| {
            let st = st.borrow();
            let st = st.as_ref().filter(|st| st.win == hwnd)?;
            st.results.get(i).map(|&r| st.index[r].path.clone())
        })
    } else {
        STATE.with(|s| s.borrow().start_tiles.get(i).and_then(|t| t.target.clone()))
    };
    if let Some(p) = path {
        dismiss(hwnd, false);
        open_path(&p);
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

unsafe fn hit(hwnd: HWND, lparam: LPARAM) -> Option<usize> {
    let searching = is_searching(menu_edit(hwnd)?);
    let p = point(lparam);
    let c = client_rect(hwnd);
    STATE.with(|s| {
        let s = s.borrow();
        let m = metrics(&s);
        START.with(|st| {
            let st = st.borrow();
            let st = st.as_ref()?;
            let n = if searching { st.results.len().min(max_rows(&c, &m)) } else { item_count(st, &s, false) };
            (0..n).find(|&i| {
                let mut r = item_rect(i, searching, &c, &m);
                if !searching {
                    r.top += sc(&s, 20);
                    r.bottom += sc(&s, 20);
                }
                contains(&r, p)
            })
        })
    })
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
            let p = STATE.with(|s| s.borrow().pal);
            let hdc = HDC(wparam.0 as *mut c_void);
            SetTextColor(hdc, rgb(p.menu_text));
            SetBkColor(hdc, rgb(field_bg(&p)));
            LRESULT(START.with(|st| st.borrow().as_ref().map_or(0, |s| s.brush.0 as isize)))
        }
        WM_START_KEY => {
            match VIRTUAL_KEY(wparam.0 as u16) {
                VK_ESCAPE => dismiss(hwnd, false),
                VK_RETURN => {
                    let sel = START.with(|st| st.borrow().as_ref().and_then(|s| s.sel));
                    if let Some(sel) = sel {
                        activate(hwnd, sel);
                    }
                }
                key @ (VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) => move_selection(hwnd, key),
                _ => {}
            }
            LRESULT(0)
        }
        WM_START_FILES => {
            // The scan left its result in the slot this window owns; a stale notice finds it empty.
            let got = START.with(|st| {
                let mut st = st.borrow_mut();
                let Some(st) = st.as_mut() else { return false };
                let files = st.files.lock().ok().and_then(|mut slot| slot.take());
                files.is_some_and(|files| {
                    st.index.extend(files);
                    st.scanning = false;
                    true
                })
            });
            if got {
                recompute(hwnd, false);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let h = hit(hwnd, lparam);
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
        WM_LBUTTONDOWN => {
            focus_field(hwnd, lparam);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if let Some(i) = hit(hwnd, lparam) {
                activate(hwnd, i);
            }
            LRESULT(0)
        }
        // Losing focus (click elsewhere) dismisses the menu.
        WM_ACTIVATE if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE => {
            dismiss(hwnd, true);
            LRESULT(0)
        }
        WM_DESTROY => {
            let closed = START.with(|st| st.borrow_mut().take_if(|st| st.win == hwnd));
            if let Some(st) = closed {
                st.cancel.store(true, Ordering::Relaxed);
                start_edit::exit();
                surface::release(surface::Slot::Start);
                for h in st.icons.into_values() {
                    if !h.is_invalid() {
                        let _ = DestroyIcon(h);
                    }
                }
                logo::clear_cache();
                let _ = DeleteObject(st.brush.into());
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
