//! Keyboard movement in the current Start view.

use super::*;

fn navigate(sel: Option<usize>, len: usize, cols: usize, key: VIRTUAL_KEY) -> Option<usize> {
    let last = len.checked_sub(1)?;
    let Some(i) = sel else { return Some(0) };
    let next = match key {
        VK_LEFT => i.saturating_sub(1),
        VK_RIGHT => i.saturating_add(1),
        VK_UP => i.saturating_sub(cols),
        VK_DOWN => i.saturating_add(cols),
        _ => i,
    };
    Some(next.min(last))
}

pub(super) unsafe fn move_selection(hwnd: HWND, key: VIRTUAL_KEY) {
    let Some(edit) = menu_edit(hwnd) else { return };
    // SAFETY: read the controls on the owning UI thread, before borrowing menu or bar state.
    let searching = is_searching(edit);
    let c = client_rect(hwnd);
    let (tiles, m) = STATE.with(|s| {
        let s = s.borrow();
        (s.start_tiles.len(), metrics(&s))
    });
    let changed = START.with(|st| {
        let mut st = st.borrow_mut();
        let Some(st) = st.as_mut().filter(|st| st.win == hwnd) else { return false };
        let (n, cols) =
            if searching { (st.results.len().min(max_rows(&c, &m)), 1) } else { (tiles, tile_cols(&c, &m)) };
        let old = st.sel;
        st.sel = navigate(old, n, cols, key);
        st.sel != old
    });
    if changed {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_without_a_tile_selection() {
        assert_eq!(navigate(None, 0, 5, VK_DOWN), None);
        assert_eq!(navigate(None, 12, 5, VK_DOWN), Some(0));
    }

    #[test]
    fn moves_and_clamps_in_tile_grid() {
        assert_eq!(navigate(Some(4), 12, 5, VK_RIGHT), Some(5));
        assert_eq!(navigate(Some(5), 12, 5, VK_LEFT), Some(4));
        assert_eq!(navigate(Some(4), 12, 5, VK_DOWN), Some(9));
        assert_eq!(navigate(Some(9), 12, 5, VK_UP), Some(4));
        assert_eq!(navigate(Some(9), 12, 5, VK_DOWN), Some(11));
        assert_eq!(navigate(Some(4), 12, 5, VK_UP), Some(0));
    }

    #[test]
    fn moves_and_clamps_in_search_rows() {
        assert_eq!(navigate(Some(0), 3, 1, VK_UP), Some(0));
        assert_eq!(navigate(Some(0), 3, 1, VK_DOWN), Some(1));
        assert_eq!(navigate(Some(2), 3, 1, VK_DOWN), Some(2));
        assert_eq!(navigate(Some(2), 3, 1, VK_UP), Some(1));
    }
}
