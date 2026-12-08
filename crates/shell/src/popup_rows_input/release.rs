//! What a released popup row does: the pure decisions about replacing or closing the popup, and
//! the `WM_LBUTTONUP` handler that acts on the row. Dispatched from `popup_rows_input.rs`.

use super::*;

/// Whether clicking a popup row that stands for bar button `kind` (a grid, pin or window group)
/// opens a replacement popup, so the current popup stays open for `popup_open` to replace without
/// animation instead of starting a close fade first.
pub(crate) fn row_reopens_popup(overflow: bool, has_bar: bool, kind: Kind, pin_opens: bool, win_count: usize) -> bool {
    overflow && has_bar && button_opens_popup(kind, pin_opens, win_count)
}

/// Whether a row popup closes once the replacement its row asked for has been tried: only if it
/// is `still_open`, so nothing replaced it. A grid row, or a group's folder row, whose swap failed
/// keeps the popup open, as closing it here would not hand the focus it holds back.
fn close_after_row(reopens: bool, page_row: bool, still_open: bool) -> bool {
    reopens && !page_row && still_open
}

/// Whether a released row may act once capture is released, which pumps messages: a row that
/// replaces the popup only while it is still `live`, the open popup and not closing. Otherwise the
/// replacement would be a fresh open that destroys the closing popup and takes the focus.
fn row_may_act(reopens: bool, live: bool) -> bool {
    !reopens || live
}

/// Whether `hwnd` is still the open popup and has not started closing.
fn is_live(hwnd: HWND) -> bool {
    STATE.with(|s| s.borrow().popup_hwnd == hwnd) && !is_closing(hwnd)
}

/// WM_LBUTTONUP: activate the pressed row if the button came up on it.
///
/// # Safety
///
/// `hwnd` must be the row popup being dispatched, with no STATE borrow held.
pub(crate) unsafe fn released(hwnd: HWND, lparam: LPARAM) {
    let (p, w) = (point(lparam), client_rect(hwnd).right);
    // A window row does what its bar button does (focus, or minimise the foreground
    // window); in the overflow popup it stands for its group and opens it like the group
    // button. A group row launches its item; an overflow pin row does what clicking the
    // pin does, and an overflow grid row opens the grid's tiles. Each reopens anchored to the
    // overflow button.
    let chosen = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let pressed = s.popup_down.take();
        let released = hit_row(&s, p, w);
        let (pin, _) = s.popup?;
        s.popup = Some((pin, released));
        let i = popup_rows::release_row(pressed, released)?;
        let (active, overflow) = (s.popup_prev, s.popup_overflow);
        if !is_list(&s) {
            // A folder showing its contents opens its page in place of the group's rows.
            if let Some(f) = popup_folder::item_folder(&s, pin, i) {
                return Some((None, None, active, overflow, Some((pin, f))));
            }
            let t = s.pins.get(pin).and_then(|p| p.items.get(i)).and_then(|it| it.target.clone());
            return Some((None, t, active, overflow, None));
        }
        popup_more::row(&s, i).map(|row| (Some(row), None, active, overflow, None))
    });
    release_capture(hwnd);
    let Some((row, target, active, overflow, folder)) = chosen else {
        let _ = InvalidateRect(Some(hwnd), None, false);
        return;
    };
    let (win, pin_row, grid_row) = match row {
        Some(popup_more::Row::Win(h)) => (Some(h), None, None),
        Some(popup_more::Row::Pin(i)) => (None, Some(i), None),
        Some(popup_more::Row::Grid(i)) => (None, None, Some(i)),
        None => (None, None, None),
    };
    let bar = GetWindow(hwnd, GW_OWNER).unwrap_or_default();
    let has_bar = !bar.0.is_null();
    let ws = match win {
        Some(h) if overflow && has_bar => STATE.with(|s| group_hwnds(&s.borrow(), h)),
        _ => vec![],
    };
    let (pin_opens, pin_wins) = match pin_row.filter(|_| has_bar) {
        Some(i) => with_bar_layout(client_rect(bar), |s, layout| {
            let opens = s.pins.get(i).is_some_and(Pin::opens_popup);
            (opens, layout.groups.of_kind(Kind::Pin(i)).len())
        }),
        None => (false, 0),
    };
    // A group's folder row is a click on the folder: without the bar, it opens in Explorer.
    let (folder, target) = match folder {
        Some((_, f)) if !has_bar => (None, Some(f.path)),
        f => (f, target),
    };
    let reopens = match (win, pin_row, grid_row) {
        (Some(_), _, _) => row_reopens_popup(overflow, has_bar, Kind::Win(0), false, ws.len()),
        (_, Some(i), _) => row_reopens_popup(overflow, has_bar, Kind::Pin(i), pin_opens, pin_wins),
        (_, _, Some(i)) => row_reopens_popup(overflow, has_bar, Kind::Grid(i), false, 0),
        _ => folder.is_some(),
    };
    if !reopens {
        close_once(hwnd);
    }
    // Releasing capture pumped: a popup that started closing meanwhile is not replaced.
    let may_act = row_may_act(reopens, is_live(hwnd));
    match win {
        Some(_) if overflow && has_bar => {
            if may_act {
                click_windows(bar, Kind::Overflow, ws, active);
            }
        }
        Some(h) => toggle(h, active),
        None => {}
    }
    if let Some(i) = pin_row.filter(|_| has_bar && may_act) {
        open_pin(bar, i, Kind::Overflow);
    }
    // A grid row replaces More with the grid's tiles, anchored to More.
    if let Some(i) = grid_row.filter(|_| has_bar && may_act) {
        if let Some(r) = button_screen_rect(bar, Kind::Overflow) {
            popup_grid_open::show_grid(bar, i, Kind::Overflow, r);
        }
    }
    let page_row = grid_row.is_some() || folder.is_some();
    // A group's folder row replaces the group's rows with its page, anchored to the same button.
    if let Some((group, f)) = folder.filter(|_| may_act) {
        popup_folder::open_item(bar, group, f);
    }
    if let Some(t) = target {
        shell_open(None, &t);
    }
    let still_open = is_live(hwnd);
    if close_after_row(reopens, page_row, still_open) {
        close_once(hwnd);
    } else if still_open {
        // The swap failed: the row is no longer pressed.
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

#[cfg(test)]
#[path = "release_tests.rs"]
mod tests;
