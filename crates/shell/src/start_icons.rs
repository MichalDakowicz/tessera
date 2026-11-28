//! Start icon cache, keyed by path and size class: a search row's small file icon is never
//! handed to a tile, which loads the shell image at its own size. Rows retain their icons
//! while painting, including across a cache trim.

use std::path::Path;
use std::rc::Rc;

use super::start_home::{Home, Line};
use super::start_search::APPS_FOLDER;
use super::*;

/// What an icon is drawn as, and so which cache it lives in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Size {
    Row = 0,
    Tile = 1,
}

/// One map per `Size`, so a lookup by `&str` needs no allocation.
pub(super) type Cache = [HashMap<String, Rc<Icon>>; 2];

/// An icon scaled once, by the posted loader, to the size it is drawn at, so painting only
/// blends a cached bitmap. `None` when the shell gave nothing.
pub(super) struct Icon(Option<logo::Img>);

impl Icon {
    pub(super) unsafe fn draw(&self, dc: HDC, row: &RECT, px: i32, left_pad: i32) {
        if let Some(img) = &self.0 {
            // SAFETY: the caller owns the paint DC and holds the icon alive for the frame.
            logo::draw(dc, img, row.left + left_pad, row.top + (row.bottom - row.top - px) / 2);
        }
    }

    /// An owned `icon` scaled to `px`; the handle is freed.
    unsafe fn from_hicon(icon: HICON, px: i32) -> Icon {
        let img = logo::from_hicon(icon, px);
        if !icon.is_invalid() {
            // SAFETY: the caller handed over an owned HICON, used no more after this.
            let _ = DestroyIcon(icon);
        }
        Icon(img)
    }
}

pub(super) fn trim(st: &mut Start, extra: usize) {
    if st.icons.iter().map(HashMap::len).sum::<usize>() + extra > 96 {
        st.icons.iter_mut().for_each(HashMap::clear);
        logo::clear_cache();
    }
}

impl Icon {
    /// Whether `draw` draws anything.
    pub(super) fn is_drawable(&self) -> bool {
        self.0.is_some()
    }

    /// Whether this is still right for drawing at `px`: every image is made at one size.
    pub(super) fn fits(&self, px: i32) -> bool {
        self.0.as_ref().is_none_or(|img| img.px == px)
    }
}

/// A row's file icon, or the stock folder, file or app icon when the shell gives none, so a
/// row never draws without one.
unsafe fn row_file_icon(path: &str) -> HICON {
    let p = Path::new(path);
    let icon = file_icon(p);
    if !icon.is_invalid() {
        return icon;
    }
    stock_icon(if p.is_dir() { SIID_FOLDER } else { SIID_DOCNOASSOC })
}

/// A result row's icon: the shell image for apps, the file's icon for files and folders, scaled
/// to `px` here, outside painting.
pub(super) unsafe fn get(hwnd: HWND, path: &str, px: i32) -> Option<Rc<Icon>> {
    // SAFETY: as for `get_with`.
    get_with(hwnd, Size::Row, path, px, || match path.strip_prefix(APPS_FOLDER) {
        Some(id) => match shellimg::from_aumid(id, px) {
            Some(img) => Icon(Some(img)),
            None => Icon::from_hicon(stock_icon(SIID_APPLICATION), px),
        },
        None => Icon::from_hicon(row_file_icon(path), px),
    })
}

/// A pinned tile's icon: the shell image at the tile size for its target, the same image the
/// rows and the bar use. `Icon(None)` when the shell has none; the tile then draws its HICON.
pub(super) unsafe fn tile(hwnd: HWND, target: &str, px: i32) -> Option<Rc<Icon>> {
    // SAFETY: as for `get_with`.
    get_with(hwnd, Size::Tile, target, px, || match target.strip_prefix(APPS_FOLDER) {
        Some(id) => Icon(shellimg::from_aumid(id, px)),
        None => Icon(shellimg::from_path(&resolve(target), px)),
    })
}

/// The cached `size` icon for `path`, or a fresh one from `load`.
unsafe fn get_with(hwnd: HWND, size: Size, path: &str, px: i32, load: impl FnOnce() -> Icon) -> Option<Rc<Icon>> {
    let cached = START.with(|st| {
        let st = st.borrow();
        let st = st.as_ref().filter(|st| st.win == hwnd && !st.closing)?;
        Some(st.icons[size as usize].get(path).cloned())
    })?;
    if let Some(icon) = cached.filter(|i| i.fits(px)) {
        return Some(icon);
    }
    // SAFETY: the UI thread has COM initialized. Shell calls can dispatch messages, so the
    // state borrow is released before looking up either sort of icon.
    let icon = Rc::new(load());
    START.with(|st| {
        let mut st = st.borrow_mut();
        let st = st.as_mut().filter(|st| st.win == hwnd && !st.closing)?;
        trim(st, 1);
        st.icons[size as usize].insert(path.to_owned(), Rc::clone(&icon));
        Some(icon)
    })
}

/// The cached shell image for tile `t` at `px`, if it is loaded and draws.
pub(super) fn tile_icon<'a>(st: &'a Start, t: &Pin, px: i32) -> Option<&'a Icon> {
    let icon = st.icons[Size::Tile as usize].get(t.target.as_deref()?)?;
    Some(icon.as_ref()).filter(|i| i.fits(px))
}

/// Whether a tile on screen has no shell image loaded at `px` yet.
pub(super) fn tiles_missing(st: &Start, tiles: &[Pin], px: i32) -> bool {
    tiles
        .iter()
        .any(|t| t.target.as_deref().is_some_and(|k| st.icons[Size::Tile as usize].get(k).is_none_or(|i| !i.fits(px))))
}

/// A cached row icon at the requested size.
pub(super) fn row_icon<'a>(st: &'a Start, path: &str, px: i32) -> Option<&'a Icon> {
    st.icons[Size::Row as usize].get(path).map(Rc::as_ref).filter(|i| i.fits(px))
}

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
            trim(st, tiles.len() + rows.len());
        }
    });
    // Shell image extraction may dispatch messages. No menu or bar state is borrowed.
    for t in &tiles {
        let _ = tile(hwnd, t, px);
    }
    for (path, px) in &rows {
        let _ = get(hwnd, path, *px);
    }
    let _ = InvalidateRect(Some(hwnd), None, false);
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
            trim(st, missing.len());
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

    /// A failed extraction must not count as an icon, or it hides the tile's stock fallback.
    #[test]
    fn failed_icons_do_not_draw() {
        // SAFETY: an invalid handle is neither scaled nor freed.
        assert!(!unsafe { Icon::from_hicon(HICON::default(), 32) }.is_drawable());
        assert!(!Icon(None).is_drawable());
        assert!(Icon(None).fits(32), "nothing to resize");
    }

    #[test]
    fn only_visible_missing_rows_are_selected() {
        let rows = [3, 1, 2, 4];
        assert_eq!(missing_rows(&rows, 3, |i| i % 2 == 0).collect::<Vec<_>>(), vec![2]);
        assert_eq!(missing_rows(&rows, 0, |_| true).count(), 0);
    }

    #[test]
    fn rows_and_tiles_use_separate_caches() {
        let mut cache: Cache = Default::default();
        cache[Size::Row as usize].insert("apps/a.txt".into(), Rc::new(Icon(None)));
        assert!(!cache[Size::Tile as usize].contains_key("apps/a.txt"));
    }
}
