//! Keyboard movement in the current Start view and its footer.

use super::*;

/// Where the footer selection goes on `key` from `foot` (`None` is the content above). Tab and
/// Shift+Tab cycle content, settings, power; Down from the content's last row (`at_bottom`)
/// enters the footer, Up leaves it, Left and Right move inside it. `None` when the key is not
/// the footer's to handle.
fn foot_step(foot: Option<Foot>, key: VIRTUAL_KEY, shift: bool, at_bottom: bool) -> Option<Option<Foot>> {
    use Foot::*;
    Some(match (foot, key) {
        (None, VK_TAB) => Some(if shift { Power } else { Settings }),
        (Some(Settings), VK_TAB) => (!shift).then_some(Power),
        (Some(Power), VK_TAB) => shift.then_some(Settings),
        (None, VK_DOWN) if at_bottom => Some(Settings),
        (None, _) => return None,
        (Some(_), VK_UP) => None,
        (Some(_), VK_LEFT) => Some(Settings),
        (Some(_), VK_RIGHT) => Some(Power),
        (f, _) => f,
    })
}

/// Whether `sel` is on the last row of `len` items in `cols` columns, or there is nothing to
/// select, so Down has nowhere to go but the footer.
fn on_last_row(sel: Option<usize>, len: usize, cols: usize) -> bool {
    match (sel, len.checked_sub(1)) {
        (_, None) => true,
        (Some(i), Some(last)) => i / cols.max(1) >= last / cols.max(1),
        (None, Some(_)) => false,
    }
}

/// The footer button holding the keyboard selection in the open menu, if any.
pub(super) fn foot_sel() -> Option<Foot> {
    START.with(|st| st.borrow().as_ref().and_then(|st| st.foot_sel))
}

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
    let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
    let c = client_rect(hwnd);
    let (tiles, m) = STATE.with(|s| {
        let s = s.borrow();
        (s.start_tiles.len(), metrics(&s))
    });
    let changed = START.with(|st| {
        let mut st = st.borrow_mut();
        let Some(st) = st.as_mut().filter(|st| st.win == hwnd) else { return false };
        // Results move inside the rows shown; tiles move over every pin and scroll to follow,
        // so Down reaches the footer only from the last pinned row.
        let (n, cols, rows) = if searching {
            (view(true, st.results.len(), 0, &c, &m).len(), 1, 0)
        } else {
            let rows = tile_rows(&c, &m);
            (if rows == 0 { 0 } else { tiles }, tile_cols(&c, &m), rows)
        };
        let keyed = !std::mem::replace(&mut st.keyed, true);
        if let Some(foot) = foot_step(st.foot_sel, key, shift, on_last_row(st.sel, n, cols)) {
            return std::mem::replace(&mut st.foot_sel, foot) != foot || keyed;
        }
        let old = (st.sel, st.top);
        st.sel = navigate(st.sel, n, cols, key);
        if let (false, Some(i)) = (searching, st.sel) {
            let top = tile_top(st.top, tiles, &c, &m);
            st.top = start_scroll::follow(top, i / cols, rows);
        }
        let hovered = st.hover.take().is_some();
        (st.sel, st.top) != old || hovered || keyed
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
    fn tab_cycles_content_settings_power() {
        use Foot::*;
        assert_eq!(foot_step(None, VK_TAB, false, false), Some(Some(Settings)));
        assert_eq!(foot_step(Some(Settings), VK_TAB, false, false), Some(Some(Power)));
        assert_eq!(foot_step(Some(Power), VK_TAB, false, false), Some(None));
        assert_eq!(foot_step(None, VK_TAB, true, false), Some(Some(Power)));
        assert_eq!(foot_step(Some(Power), VK_TAB, true, false), Some(Some(Settings)));
        assert_eq!(foot_step(Some(Settings), VK_TAB, true, false), Some(None));
    }

    #[test]
    fn down_past_last_row_enters_footer_and_up_leaves() {
        use Foot::*;
        assert_eq!(foot_step(None, VK_DOWN, false, true), Some(Some(Settings)));
        assert_eq!(foot_step(None, VK_DOWN, false, false), None);
        assert_eq!(foot_step(None, VK_RIGHT, false, true), None);
        assert_eq!(foot_step(Some(Settings), VK_RIGHT, false, false), Some(Some(Power)));
        assert_eq!(foot_step(Some(Power), VK_LEFT, false, false), Some(Some(Settings)));
        assert_eq!(foot_step(Some(Power), VK_DOWN, false, false), Some(Some(Power)));
        assert_eq!(foot_step(Some(Power), VK_UP, false, false), Some(None));
    }

    #[test]
    fn last_row_of_grid_and_list() {
        assert!(on_last_row(None, 0, 5));
        assert!(!on_last_row(None, 12, 5));
        assert!(!on_last_row(Some(9), 12, 5));
        assert!(on_last_row(Some(10), 12, 5));
        assert!(on_last_row(Some(11), 12, 5));
        assert!(!on_last_row(Some(1), 3, 1));
        assert!(on_last_row(Some(2), 3, 1));
    }

    #[test]
    fn down_past_visible_rows_scrolls_before_the_footer() {
        // 30 pins in 5 columns, 5 rows on screen: Down from row 4 goes to row 5 and scrolls one.
        let (n, cols, rows) = (30, 5, 5);
        assert!(!on_last_row(Some(22), n, cols));
        let next = navigate(Some(22), n, cols, VK_DOWN).unwrap();
        assert_eq!(next, 27);
        assert_eq!(start_scroll::follow(0, next / cols, rows), 1);
        // From the last pinned row Down enters the footer.
        assert!(on_last_row(Some(27), n, cols));
        assert_eq!(foot_step(None, VK_DOWN, false, on_last_row(Some(27), n, cols)), Some(Some(Foot::Settings)));
        // Up back to the first row scrolls back to the top.
        let up = navigate(Some(7), n, cols, VK_UP).unwrap();
        assert_eq!(start_scroll::follow(1, up / cols, rows), 0);
    }

    #[test]
    fn moves_and_clamps_in_search_rows() {
        assert_eq!(navigate(Some(0), 3, 1, VK_UP), Some(0));
        assert_eq!(navigate(Some(0), 3, 1, VK_DOWN), Some(1));
        assert_eq!(navigate(Some(2), 3, 1, VK_DOWN), Some(2));
        assert_eq!(navigate(Some(2), 3, 1, VK_UP), Some(1));
    }
}
