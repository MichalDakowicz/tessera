//! Start menu actions: search results recomputed for the query, and an item of the current view
//! launched (or the home view's "Show all" folded).

use super::start_home::{Line, Slot};
use super::start_search::search;
use super::*;

pub(super) unsafe fn recompute(hwnd: HWND, reset_selection: bool) {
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

/// Act on item `i` of the current view: launch it and close the menu, or for the home view's
/// "Show all" / "Show less", fold the pinned tiles. Items off screen (scrolled away or under the
/// footer) are never launched; the keyboard scrolls its selection into view first.
/// A recent file is checked again just before it opens: one gone since the scan only beeps.
pub(super) unsafe fn activate(hwnd: HWND, i: usize) {
    let Some(edit) = menu_edit(hwnd) else { return };
    let searching = is_searching(edit);
    let c = client_rect(hwnd);
    let mut recent = false;
    let path = STATE.with(|s| {
        let s = s.borrow();
        let m = metrics(&s);
        START.with(|st| {
            let mut st = st.borrow_mut();
            let st = st.as_mut().filter(|st| st.win == hwnd && !st.closing)?;
            if searching {
                let r = *st.results.get(i).filter(|_| rows_view(st.results.len(), &c, &m).contains(&i))?;
                return Some(st.index[r].path.clone());
            }
            let h = start_home::of(st, s.start_tiles.len(), &c, &m);
            // Neither Enter nor a click acts on an item scrolled out of view.
            if !h.visible(st.scroll.clamp(0, h.max_scroll())).contains(&i) {
                return None;
            }
            match h.slot(i)? {
                Slot::More => {
                    st.expanded = !st.expanded;
                    // The action keeps its slot; whatever was under the pointer moved.
                    st.hover = None;
                    let h = start_home::of(st, s.start_tiles.len(), &c, &m);
                    st.scroll = st.scroll.clamp(0, h.max_scroll());
                    None
                }
                Slot::Tile(t) => s.start_tiles.get(t)?.target.clone(),
                Slot::Recent(r) => {
                    recent = true;
                    Some(st.recent.get(r)?.path.clone())
                }
                Slot::Line(j) => match st.all.get(j)? {
                    &Line::App(a) => Some(st.index[a].path.clone()),
                    Line::Letter(_) => None,
                },
            }
        })
    });
    match path {
        Some(p) if recent && !start_recent::local_file(&p) => pins::beep(),
        Some(p) => {
            open_path(&p);
            dismiss(hwnd, focus::Close::Launch);
        }
        None => {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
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
