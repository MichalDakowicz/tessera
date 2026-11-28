//! Keyboard movement in the current Start view and its footer.

use super::*;

/// Where the footer selection goes on `key` from `foot` (`None` is the content above), over the
/// buttons `order` (see `feet`). Tab and Shift+Tab cycle content, account, settings, power;
/// Down from the content's last row (`at_bottom`) enters the footer, Up leaves it, Left and
/// Right move inside it. `None` when the key is not the footer's to handle.
fn foot_step(
    foot: Option<Foot>,
    key: VIRTUAL_KEY,
    shift: bool,
    at_bottom: bool,
    order: &[Foot],
) -> Option<Option<Foot>> {
    let (first, last) = (order.first().copied(), order.last().copied());
    let at = |f| order.iter().position(|&o| o == f);
    let prev = |f| at(f).and_then(|i| i.checked_sub(1)).map(|i| order[i]);
    let next = |f| at(f).and_then(|i| order.get(i + 1).copied());
    Some(match (foot, key) {
        (None, VK_TAB) => {
            if shift {
                last
            } else {
                first
            }
        }
        (Some(f), VK_TAB) => {
            if shift {
                prev(f)
            } else {
                next(f)
            }
        }
        (None, VK_DOWN) if at_bottom => first,
        (None, _) => return None,
        (Some(_), VK_UP) => None,
        (Some(f), VK_LEFT) => prev(f).or(Some(f)),
        (Some(f), VK_RIGHT) => next(f).or(Some(f)),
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
/// A selection on a button the config has since hidden counts as the next shown one.
pub(super) fn foot_sel() -> Option<Foot> {
    let show = STATE.with(|s| s.borrow().cfg.start.show_account);
    START.with(|st| st.borrow().as_ref().and_then(|st| shown(st.foot_sel, start_footer::order(show, st))))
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
    let (tiles, m, show_account) = STATE.with(|s| {
        let s = s.borrow();
        (s.start_tiles.len(), metrics(&s), s.cfg.start.show_account)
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
        let order = start_footer::order(show_account, st);
        let from = shown(st.foot_sel, order);
        if let Some(foot) = foot_step(from, key, shift, on_last_row(st.sel, n, cols), order) {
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

    /// The footer with the account shown, and without it.
    const WITH: &[Foot] = &[Foot::Account, Foot::Settings, Foot::Power];
    const WITHOUT: &[Foot] = &[Foot::Settings, Foot::Power];

    #[test]
    fn tab_cycles_content_account_settings_power() {
        use Foot::*;
        let tab = |f, shift| foot_step(f, VK_TAB, shift, false, WITH);
        assert_eq!(tab(None, false), Some(Some(Account)));
        assert_eq!(tab(Some(Account), false), Some(Some(Settings)));
        assert_eq!(tab(Some(Settings), false), Some(Some(Power)));
        assert_eq!(tab(Some(Power), false), Some(None));
        assert_eq!(tab(None, true), Some(Some(Power)));
        assert_eq!(tab(Some(Power), true), Some(Some(Settings)));
        assert_eq!(tab(Some(Settings), true), Some(Some(Account)));
        assert_eq!(tab(Some(Account), true), Some(None));
    }

    #[test]
    fn tab_skips_a_hidden_account() {
        use Foot::*;
        let tab = |f, shift| foot_step(f, VK_TAB, shift, false, WITHOUT);
        assert_eq!(tab(None, false), Some(Some(Settings)));
        assert_eq!(tab(Some(Power), false), Some(None));
        assert_eq!(tab(Some(Settings), true), Some(None));
        assert_eq!(foot_step(Some(Settings), VK_LEFT, false, false, WITHOUT), Some(Some(Settings)));
        // An account selection left over from a config change leaves the footer on Tab.
        assert_eq!(tab(Some(Account), false), Some(None));
    }

    #[test]
    fn keys_on_a_hidden_account_start_from_the_gear() {
        use Foot::*;
        let from = shown(Some(Account), WITHOUT);
        assert_eq!(from, Some(Settings));
        assert_eq!(foot_step(from, VK_RIGHT, false, false, WITHOUT), Some(Some(Power)));
        assert_eq!(foot_step(from, VK_LEFT, false, false, WITHOUT), Some(Some(Settings)));
        assert_eq!(foot_step(from, VK_TAB, false, false, WITHOUT), Some(Some(Power)));
    }

    #[test]
    fn down_past_last_row_enters_footer_and_up_leaves() {
        use Foot::*;
        let step = |f, key, bottom| foot_step(f, key, false, bottom, WITH);
        assert_eq!(step(None, VK_DOWN, true), Some(Some(Account)));
        assert_eq!(foot_step(None, VK_DOWN, false, true, WITHOUT), Some(Some(Settings)));
        assert_eq!(step(None, VK_DOWN, false), None);
        assert_eq!(step(None, VK_RIGHT, true), None);
        assert_eq!(step(Some(Account), VK_RIGHT, false), Some(Some(Settings)));
        assert_eq!(step(Some(Settings), VK_RIGHT, false), Some(Some(Power)));
        assert_eq!(step(Some(Power), VK_RIGHT, false), Some(Some(Power)));
        assert_eq!(step(Some(Power), VK_LEFT, false), Some(Some(Settings)));
        assert_eq!(step(Some(Account), VK_LEFT, false), Some(Some(Account)));
        assert_eq!(step(Some(Power), VK_DOWN, false), Some(Some(Power)));
        assert_eq!(step(Some(Power), VK_UP, false), Some(None));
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
        assert_eq!(foot_step(None, VK_DOWN, false, on_last_row(Some(27), n, cols), WITH), Some(Some(Foot::Account)));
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
