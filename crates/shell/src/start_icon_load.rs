//! Loading the Start icons the screen lacks (see `start_icons`): found during a paint, fetched
//! from a posted message after it, a bounded batch at a time, so painting never waits on the
//! shell and only draws cached, already scaled bitmaps.

use super::start_home::{Home, Line};
use super::start_icons::{fill_tile_fallbacks, get, row_icon, tile, tile_icon, tiles_missing, trim};
use super::*;

/// Whether something on the home view's screen has no icon loaded yet: a tile's shell image,
/// a recent file's or an app's row icon.
pub(super) fn home_missing(st: &Start, s: &State, h: &Home) -> bool {
    let scroll = st.scroll.clamp(0, h.max_scroll());
    let tiles = s.start_tiles.get(h.shown_in(scroll, 1)).unwrap_or_default();
    tiles_missing(st, tiles, h.m.tile_icon) || home_rows(st, h, scroll).any(|(p, px)| row_icon(st, p, px).is_none())
}

/// The row icons on the home view's screen, as paths with their sizes: recent files, then apps.
fn home_rows<'a>(st: &'a Start, h: &Home, scroll: i32) -> impl Iterator<Item = (&'a str, i32)> + 'a {
    let (rec_px, list_px) = (h.m.row_icon, h.m.list_icon);
    let recent = h.shown_in(scroll, 2).filter_map(move |i| st.recent.get(i)).map(move |f| (f.path.as_str(), rec_px));
    let apps = h.shown_in(scroll, 3).filter_map(move |j| match st.all.get(j) {
        Some(&Line::App(a)) => Some((st.index[a].path.as_str(), list_px)),
        _ => None,
    });
    recent.chain(apps)
}

pub(super) fn rows_missing(st: &Start, shown: usize, px: i32) -> bool {
    missing_rows(&st.results, shown, |i| row_icon(st, &st.index[i].path, px).is_none()).next().is_some()
}

fn missing_rows<'a>(
    results: &'a [usize],
    shown: usize,
    missing: impl Fn(usize) -> bool + 'a,
) -> impl Iterator<Item = usize> + 'a {
    results.iter().take(shown).copied().filter(move |&i| missing(i))
}

/// Ask for the missing tile images once; `load_tiles` fetches them after this paint.
pub(super) fn request_tiles(hwnd: HWND, st: &mut Start) {
    if !st.icons_pending {
        // SAFETY: posting to this thread's live menu window pumps nothing.
        st.icons_pending = unsafe { PostMessageW(Some(hwnd), WM_START_ICONS, WPARAM(0), LPARAM(0)) }.is_ok();
    }
}

/// Load the icons on screen that the cache lacks (tiles, recent files, apps or results), then
/// repaint. Runs from
/// a posted message, never from `WM_PAINT`, so a slow shell lookup does not stall a frame.
/// The request stays pending for the whole pass: a paint the shell dispatches meanwhile posts
/// no duplicate, and the repaint after it asks again for anything still missing.
pub(super) unsafe fn load_tiles(hwnd: HWND) {
    load_missing(hwnd);
    START.with(|st| {
        if let Some(st) = st.borrow_mut().as_mut().filter(|st| st.win == hwnd) {
            st.icons_pending = false;
        }
    });
}

unsafe fn load_missing(hwnd: HWND) {
    let Some(edit) = menu_edit(hwnd) else { return };
    if is_searching(edit) {
        load_rows(hwnd);
        return;
    }
    let c = client_rect(hwnd);
    // Only the misses are copied out, and only here, a bounded batch of rows at a time.
    let (tiles, rows, px) = STATE.with(|s| {
        let s = s.borrow();
        let m = metrics(&s);
        START.with(|st| {
            let st = st.borrow();
            let Some(st) = st.as_ref().filter(|st| st.win == hwnd && !st.closing) else { return Default::default() };
            let h = start_home::of(st, s.start_tiles.len(), &c, &m);
            let scroll = st.scroll.clamp(0, h.max_scroll());
            let shown = s.start_tiles.get(h.shown_in(scroll, 1)).unwrap_or_default();
            let tiles: Vec<String> = shown
                .iter()
                .filter(|t| tile_icon(st, t, m.tile_icon).is_none())
                .filter_map(|t| t.target.clone())
                .collect();
            let rows: Vec<(String, i32)> = home_rows(st, &h, scroll)
                .filter(|&(p, px)| row_icon(st, p, px).is_none())
                .take(16)
                .map(|(p, px)| (p.to_owned(), px))
                .collect();
            (tiles, rows, m.tile_icon)
        })
    });
    if tiles.is_empty() && rows.is_empty() {
        return;
    }
    START.with(|st| {
        if let Some(st) = st.borrow_mut().as_mut().filter(|st| st.win == hwnd && !st.closing) {
            trim(&mut st.icons, rows.len());
        }
    });
    // Shell image extraction may dispatch messages. No menu or bar state is borrowed.
    for t in &tiles {
        let _ = tile(hwnd, t, px);
    }
    for (path, px) in &rows {
        let _ = get(hwnd, path, *px);
    }
    if !tiles.is_empty() {
        fallbacks(hwnd, &c);
    }
    let _ = InvalidateRect(Some(hwnd), None, false);
}

/// Scale the pin icon of each tile on screen whose shell image came back empty, under fresh
/// borrows of the live pins (the shell calls before may have dispatched a reload).
unsafe fn fallbacks(hwnd: HWND, c: &RECT) {
    STATE.with(|s| {
        let s = s.borrow();
        let m = metrics(&s);
        START.with(|st| {
            let mut st = st.borrow_mut();
            let Some(st) = st.as_mut().filter(|st| st.win == hwnd && !st.closing) else { return };
            let h = start_home::of(st, s.start_tiles.len(), c, &m);
            let shown = s.start_tiles.get(h.shown_in(st.scroll.clamp(0, h.max_scroll()), 1)).unwrap_or_default();
            // SAFETY: the pins are borrowed for the call, which dispatches nothing.
            fill_tile_fallbacks(&mut st.icons, shown, m.tile_icon);
        });
    });
}

/// Copy only a bounded batch of missing paths before shell calls can dispatch messages.
unsafe fn load_rows(hwnd: HWND) {
    let c = client_rect(hwnd);
    let (shown, px) = STATE.with(|s| {
        let s = s.borrow();
        let m = metrics(&s);
        (max_rows(&c, &m), m.row_icon)
    });
    let missing: Vec<String> = START.with(|st| {
        let st = st.borrow();
        let Some(st) = st.as_ref().filter(|st| st.win == hwnd && !st.closing) else { return vec![] };
        missing_rows(&st.results, shown, |i| row_icon(st, &st.index[i].path, px).is_none())
            .map(|i| &st.index[i].path)
            .take(16)
            .cloned()
            .collect()
    });
    if missing.is_empty() {
        return;
    }
    START.with(|st| {
        if let Some(st) = st.borrow_mut().as_mut().filter(|st| st.win == hwnd && !st.closing) {
            trim(&mut st.icons, missing.len());
        }
    });
    for path in &missing {
        let _ = get(hwnd, path, px);
    }
    let _ = InvalidateRect(Some(hwnd), None, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_visible_missing_rows_are_selected() {
        let rows = [3, 1, 2, 4];
        assert_eq!(missing_rows(&rows, 3, |i| i % 2 == 0).collect::<Vec<_>>(), vec![2]);
        assert_eq!(missing_rows(&rows, 0, |_| true).count(), 0);
    }
}
