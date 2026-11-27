//! Start menu window procedures: the menu wndproc (keys, mouse, results, teardown) and the
//! search box subclass, plus the actions they trigger (recompute, launch, hit testing).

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
        WM_KEYDOWN if matches!(wparam.0 as u16, 0x26 | 0x28 | 0x0D | 0x1B) => {
            SendMessageW(parent, WM_START_KEY, Some(wparam), Some(LPARAM(0)));
            return LRESULT(0);
        }
        // Swallow the char for Enter/Esc so the edit does not beep.
        WM_CHAR if matches!(wparam.0, 0x0D | 0x1B) => return LRESULT(0),
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, Some(edit_proc), 1);
        }
        _ => {}
    }
    let r = DefSubclassProc(hwnd, msg, wparam, lparam);
    // The control draws typing, selection, focus and scrolling itself, outside WM_PAINT, which
    // leaves alpha 0 on the alpha path. Repaint through our own paint right away.
    if start_edit::redraws(msg, wparam) && start_edit::wanted() {
        let _ = RedrawWindow(Some(hwnd), None, None, RDW_INVALIDATE | RDW_UPDATENOW);
    }
    r
}

unsafe fn recompute(hwnd: HWND) {
    let c = client_rect(hwnd);
    let rows = STATE.with(|s| max_rows(&c, &metrics(&s.borrow())));
    let edit = START.with(|st| st.borrow().as_ref().map(|st| st.edit));
    let q = edit.map(edit_text).unwrap_or_default();
    START.with(|st| {
        st.borrow_mut().as_mut().map(|st| {
            st.results = search(&st.index, &q, st.sort, rows);
            st.sel = 0;
            st.hover = None;
            st.edit
        })
    });
    if let Some(edit) = edit {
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
    ShellExecuteW(None, w!("open"), PCWSTR(t.as_ptr()), None, None, SW_SHOWNORMAL);
}

/// Launch item `i` of the current view and close the menu.
unsafe fn activate(hwnd: HWND, i: usize) {
    let searching = START.with(|st| st.borrow().as_ref().map(|st| st.edit)).is_some_and(is_searching);
    let path = STATE.with(|s| {
        START.with(|st| {
            let st = st.borrow();
            let st = st.as_ref()?;
            if searching {
                st.results.get(i).map(|&r| st.index[r].path.clone())
            } else {
                s.borrow().start_tiles.get(i).and_then(|t| t.target.clone())
            }
        })
    });
    if let Some(p) = path {
        open_path(&p);
        let _ = DestroyWindow(hwnd);
    }
}

/// A click in the search field outside the edit control (its padding) focuses the edit and puts the
/// caret at the end, as a click on the control itself would.
unsafe fn focus_field(hwnd: HWND, lparam: LPARAM) {
    let p = point(lparam);
    let c = client_rect(hwnd);
    let field = STATE.with(|s| field_rect(&c, &metrics(&s.borrow())));
    let edit = START.with(|st| st.borrow().as_ref().map(|st| st.edit));
    if let Some(edit) = edit.filter(|_| contains(&field, p)) {
        // No borrow is held: SetFocus and SendMessage can run other window procedures.
        let _ = SetFocus(Some(edit));
        let n = GetWindowTextLengthW(edit).max(0) as usize;
        SendMessageW(edit, EM_SETSEL, Some(WPARAM(n)), Some(LPARAM(n as isize)));
    }
}

unsafe fn hit(hwnd: HWND, lparam: LPARAM) -> Option<usize> {
    let p = point(lparam);
    let c = client_rect(hwnd);
    let searching = START.with(|st| st.borrow().as_ref().map(|st| st.edit)).is_some_and(is_searching);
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
            recompute(hwnd);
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
            match wparam.0 as u16 {
                0x1B => {
                    let _ = DestroyWindow(hwnd);
                }
                0x0D => {
                    let sel = START.with(|st| st.borrow().as_ref().map_or(0, |s| s.sel));
                    activate(hwnd, sel);
                }
                k => {
                    START.with(|st| {
                        if let Some(st) = st.borrow_mut().as_mut() {
                            let n = st.results.len();
                            if k == 0x28 && st.sel + 1 < n {
                                st.sel += 1;
                            } else if k == 0x26 && st.sel > 0 {
                                st.sel -= 1;
                            }
                        }
                    });
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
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
                recompute(hwnd);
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
            close_on_focus_loss(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            start_edit::exit();
            surface::release(surface::Slot::Start);
            START.with(|st| {
                if let Some(mut st) = st.borrow_mut().take() {
                    st.cancel.store(true, Ordering::Relaxed);
                    for (_, h) in st.icons.drain() {
                        if !h.is_invalid() {
                            let _ = DestroyIcon(h);
                        }
                    }
                    logo::clear_cache();
                    let _ = DeleteObject(st.brush.into());
                }
            });
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
