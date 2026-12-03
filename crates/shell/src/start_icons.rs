//! Start icon cache, keyed by path and size class: a search row's small file icon is never
//! handed to a tile, which loads the shell image at its own size. Rows retain their icons
//! while painting, including across a cache trim. What is missing on screen is found and
//! loaded in `start_icon_load`.

use std::path::Path;
use std::rc::Rc;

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

/// Make room for `extra` row icons. Only search and list rows are evicted: the pinned tiles are
/// few, bounded by the config, and kept for as long as Start is open, so each tile image is
/// made at most once per open.
pub(super) fn trim(icons: &mut Cache, extra: usize) {
    if icons[Size::Row as usize].len() + extra > 96 {
        icons[Size::Row as usize] = HashMap::new();
    }
}

/// Whether a tile's cached shell lookup came back empty, so its pin icon is scaled in instead.
pub(super) fn needs_fallback(icon: Option<&Rc<Icon>>) -> bool {
    icon.is_some_and(|i| !i.is_drawable())
}

/// Give every tile in `tiles` whose shell image was empty its pin `HICON`, scaled once (or
/// taken from the draw cache the first paint filled) and kept in the tile cache. Nothing here
/// dispatches messages, so the pins borrowed from the bar state stay live.
pub(super) unsafe fn fill_tile_fallbacks(icons: &mut Cache, tiles: &[Pin], px: i32) {
    for t in tiles {
        let Some(key) = t.target.as_deref() else { continue };
        let cache = &mut icons[Size::Tile as usize];
        if needs_fallback(cache.get(key)) && !t.icon.is_invalid() {
            // SAFETY: the pin owns its live HICON for as long as the caller's borrow holds.
            cache.insert(key.to_owned(), Rc::new(Icon(logo::take_scaled(t.icon, px))));
        }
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
        // The shell item image has no shortcut-arrow overlay, which `SHGetFileInfo` adds to a
        // `.lnk`; the HICON route stays as the fallback for items it cannot image.
        None => match shellimg::from_path(Path::new(path), px) {
            Some(img) => Icon(Some(img)),
            None => Icon::from_hicon(row_file_icon(path), px),
        },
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
        trim(&mut st.icons, 1);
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
    fn trimming_evicts_rows_but_never_tiles() {
        let mut cache: Cache = Default::default();
        cache[Size::Tile as usize].insert("app".into(), Rc::new(Icon(None)));
        for i in 0..96 {
            cache[Size::Row as usize].insert(format!("row{i}"), Rc::new(Icon(None)));
        }
        trim(&mut cache, 1);
        assert!(cache[Size::Row as usize].is_empty());
        assert!(cache[Size::Tile as usize].contains_key("app"), "tiles stay while Start is open");
        cache[Size::Row as usize].insert("a".into(), Rc::new(Icon(None)));
        trim(&mut cache, 1);
        assert_eq!(cache[Size::Row as usize].len(), 1, "under the cap nothing goes");
    }

    /// Only a looked-up tile with no shell image takes the pin icon; one not looked up yet
    /// waits for the loader, and a drawable one is left alone.
    #[test]
    fn only_empty_shell_images_take_the_pin_icon() {
        assert!(needs_fallback(Some(&Rc::new(Icon(None)))));
        assert!(!needs_fallback(None));
        let mut cache: Cache = Default::default();
        // SAFETY: no pin icon is valid, so nothing is scaled.
        unsafe { fill_tile_fallbacks(&mut cache, &[], 32) };
        assert!(cache[Size::Tile as usize].is_empty());
    }

    #[test]
    fn rows_and_tiles_use_separate_caches() {
        let mut cache: Cache = Default::default();
        cache[Size::Row as usize].insert("apps/a.txt".into(), Rc::new(Icon(None)));
        assert!(!cache[Size::Tile as usize].contains_key("apps/a.txt"));
    }
}
