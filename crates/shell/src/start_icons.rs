//! Start icon cache, keyed by path and size class: a search row's small file icon is never
//! handed to a tile, which loads the shell image at its own size. Rows retain their icons
//! while painting, including across a cache trim. What is missing on screen is found and
//! loaded in `start_icon_load`.

use std::path::Path;
use std::rc::Rc;

use windows::Win32::System::WindowsProgramming::DRIVE_REMOTE;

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

/// Whether `path` points to a network location: a UNC path (`\\server\share`, `//server/share`,
/// `\\?\UNC\...`, `\\.\UNC\...`) or a drive letter whose `drive_type` reports `DRIVE_REMOTE`.
fn is_network_with(path: &str, drive_type: impl FnOnce([u16; 4]) -> u32) -> bool {
    let b = path.as_bytes();
    let sep = |c: u8| c == b'\\' || c == b'/';
    if b.len() >= 2 && sep(b[0]) && sep(b[1]) {
        if b.len() >= 4 && matches!(b[2], b'?' | b'.') && sep(b[3]) {
            let rest = &b[4..];
            if rest.len() >= 4 && rest[..3].eq_ignore_ascii_case(b"UNC") && sep(rest[3]) {
                return true;
            }
            return drive_letter_root(rest).is_some_and(|root| drive_type(root) == DRIVE_REMOTE);
        }
        return true;
    }
    drive_letter_root(b).is_some_and(|root| drive_type(root) == DRIVE_REMOTE)
}

/// Terminated drive root (`"X:\"`) when `b` starts with an ASCII drive letter and `:`.
fn drive_letter_root(b: &[u8]) -> Option<[u16; 4]> {
    let d = b.first().copied().filter(u8::is_ascii_alphabetic)?;
    (b.get(1) == Some(&b':')).then_some([u16::from(d.to_ascii_uppercase()), u16::from(b':'), u16::from(b'\\'), 0])
}

/// Whether `path` is on a network share or mapped network drive, where shell icon extraction on
/// the UI thread could block on an unreachable server.
fn is_network_path(path: &str) -> bool {
    is_network_with(path, |root| {
        // SAFETY: `root` is a NUL-terminated "X:\" string that outlives the call.
        unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) }
    })
}

/// Whether `path` is a Windows shortcut (`.lnk`), whose `SHGetFileInfoW` icon carries the
/// shortcut-arrow overlay.
fn is_shortcut(path: &str) -> bool {
    Path::new(path).extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
}

/// A row's fallback icon when the shell item image is unavailable: the stock application icon
/// for `.lnk` shortcuts (avoiding the shortcut-arrow overlay from `SHGetFileInfoW`), or the
/// file's icon / stock folder or document icon for other items.
unsafe fn row_fallback_icon(path: &str) -> HICON {
    if is_shortcut(path) {
        return stock_icon(SIID_APPLICATION);
    }
    let p = Path::new(path);
    let icon = file_icon(p);
    if !icon.is_invalid() {
        return icon;
    }
    stock_icon(if p.is_dir() { SIID_FOLDER } else { SIID_DOCNOASSOC })
}

/// A result row's icon: the shell image for apps, the file's icon for files and folders, scaled
/// to `px` here, outside painting. Network paths skip shell extraction so an unreachable share
/// cannot stall the UI thread.
pub(super) unsafe fn get(hwnd: HWND, path: &str, px: i32) -> Option<Rc<Icon>> {
    // SAFETY: as for `get_with`.
    get_with(hwnd, Size::Row, path, px, || load_row(path, px))
}

/// Load a row icon with COM and GDI+ initialized.
pub(super) unsafe fn load_row(path: &str, px: i32) -> Icon {
    match path.strip_prefix(APPS_FOLDER) {
        Some(id) => match shellimg::from_aumid(id, px) {
            Some(img) => Icon(Some(img)),
            None => Icon::from_hicon(stock_icon(SIID_APPLICATION), px),
        },
        None if is_network_path(path) => Icon::from_hicon(stock_icon(SIID_APPLICATION), px),
        // The shell item image has no shortcut-arrow overlay, which `SHGetFileInfo` adds to a
        // `.lnk`; on failure, `.lnk` uses the stock app icon while other files use `SHGetFileInfo`.
        None => match shellimg::from_path(Path::new(path), px) {
            Some(img) => Icon(Some(img)),
            None => Icon::from_hicon(row_fallback_icon(path), px),
        },
    }
}

/// A pinned tile's icon: the shell image at the tile size for its target, the same image the
/// rows and the bar use. `Icon(None)` when the shell has none or on a network path; the tile
/// then draws its HICON.
pub(super) unsafe fn tile(hwnd: HWND, target: &str, px: i32) -> Option<Rc<Icon>> {
    // SAFETY: as for `get_with`.
    get_with(hwnd, Size::Tile, target, px, || load_tile(target, px))
}

/// Load a tile icon with COM and GDI+ initialized.
pub(super) unsafe fn load_tile(target: &str, px: i32) -> Icon {
    match target.strip_prefix(APPS_FOLDER) {
        Some(id) => Icon(shellimg::from_aumid(id, px)),
        None if is_network_path(target) => Icon(None),
        None => {
            let p = resolve(target);
            if is_network_path(&p.to_string_lossy()) {
                Icon(None)
            } else {
                Icon(shellimg::from_path(&p, px))
            }
        }
    }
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
#[path = "start_icons_tests.rs"]
mod tests;
