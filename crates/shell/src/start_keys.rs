//! Keyboard movement in the current Start view and its footer.

use super::start_home::Home;
use super::start_home_keys::Move;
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

pub(super) fn home_end_to_menu(searching: bool) -> bool {
    !searching
}

fn navigate(sel: Option<usize>, len: usize, cols: usize, key: VIRTUAL_KEY) -> Option<usize> {
    let last = len.checked_sub(1)?;
    let Some(i) = sel else { return Some(0) };
    let next = match key {
        VK_PRIOR => i.saturating_sub(len.max(1)),
        VK_NEXT => i.saturating_add(len.max(1)),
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
    let (pins, m, show_account) = STATE.with(|s| {
        let s = s.borrow();
        (s.start_tiles.len(), metrics(&s), s.cfg.start.show_account)
    });
    let changed = START.with(|st| {
        let mut st = st.borrow_mut();
        let Some(st) = st.as_mut().filter(|st| st.win == hwnd) else { return false };
        let keyed = !std::mem::replace(&mut st.keyed, true);
        let order = start_footer::order(show_account, st);
        let old = (st.sel, st.scroll, shown(st.foot_sel, order));
        if searching {
            // Results move inside the rows shown.
            let n = rows_view(st.results.len(), &c, &m).len();
            let from = shown(st.foot_sel, order);
            match foot_step(from, key, shift, on_last_row(st.sel, n, 1), order) {
                Some(foot) => st.foot_sel = foot,
                None => st.sel = navigate(st.sel, n, 1, key),
            }
        } else {
            home_key(st, &start_home::of(st, pins, &c, &m), key, shift, order);
        }
        let hovered = st.hover.take().is_some();
        (st.sel, st.scroll, shown(st.foot_sel, order)) != old || hovered || keyed
    });
    if changed {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

/// A key in the home view: inside the footer as before, else over the sections, handing over
/// to the footer past either end. Tab out of the footer lands on a section's first item, Up
/// goes back to the content's selection. Whatever the content selection ends on is scrolled
/// into view.
fn home_key(st: &mut Start, h: &Home, key: VIRTUAL_KEY, shift: bool, order: &[Foot]) {
    if st.foot_sel.is_none() && matches!(key, VK_HOME | VK_END | VK_PRIOR | VK_NEXT) {
        st.sel = h.page_target(st.sel, key, &st.all);
        st.scroll = page_scroll(h, st.scroll, st.sel, key, &st.all);
        return;
    }
    match home_target(shown(st.foot_sel, order), st.sel, h, key, shift, order, &st.all) {
        Target::Foot(foot) => st.foot_sel = foot,
        Target::Content(sel) => {
            st.foot_sel = None;
            st.sel = sel;
            st.scroll = reveal_scroll(h, st.scroll, sel, &st.all);
        }
        Target::Stay => {}
    }
}

/// Where a home view key leaves the keyboard selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    /// In the footer, on this button (`None` only when the footer had none to give).
    Foot(Option<Foot>),
    /// In the content, on this slot.
    Content(Option<usize>),
    Stay,
}

/// Where `key` moves the home selection from footer button `foot` or content slot `sel`.
fn home_target(
    foot: Option<Foot>,
    sel: Option<usize>,
    h: &Home,
    key: VIRTUAL_KEY,
    shift: bool,
    order: &[Foot],
    lines: &[start_home::Line],
) -> Target {
    match foot {
        Some(f) => match foot_step(Some(f), key, shift, false, order) {
            Some(None) if key == VK_TAB => Target::Content(h.entry(shift, lines)),
            Some(None) => Target::Content(sel),
            Some(foot) => Target::Foot(foot),
            None => Target::Stay,
        },
        None => match h.step(sel, key, shift, lines) {
            Move::To(i) => Target::Content(Some(i)),
            Move::Footer => Target::Foot(foot_step(None, key, shift, true, order).flatten()),
            Move::Stay => Target::Stay,
        },
    }
}

/// The scroll offset that shows slot `sel` in context, from `scroll`.
fn reveal_scroll(h: &Home, scroll: i32, sel: Option<usize>, lines: &[start_home::Line]) -> i32 {
    let max = h.max_scroll();
    let scroll = scroll.clamp(0, max);
    match sel.and_then(|i| h.slot(i)) {
        Some(s) => start_scroll::follow(scroll, h.reveal(s, lines), h.view_top, h.view_bottom, max),
        None => scroll,
    }
}

/// The scroll offset after a boundary or page key: `0` at the top, else `reveal_scroll`.
fn page_scroll(h: &Home, scroll: i32, sel: Option<usize>, key: VIRTUAL_KEY, lines: &[start_home::Line]) -> i32 {
    if key == VK_HOME || (key == VK_PRIOR && sel == h.page_target(None, VK_HOME, lines)) {
        0
    } else {
        reveal_scroll(h, scroll, sel, lines)
    }
}

#[cfg(test)]
#[path = "start_keys_tests.rs"]
mod tests;
