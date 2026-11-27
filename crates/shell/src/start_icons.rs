//! Start icon cache. Rows retain their icons while painting, including across a cache trim.

use std::path::Path;
use std::rc::Rc;

use super::start_search::APPS_FOLDER;
use super::*;

pub(super) enum Icon {
    File(HICON),
    App(Option<logo::Img>),
}

impl Drop for Icon {
    fn drop(&mut self) {
        if let Self::File(icon) = self {
            if !icon.is_invalid() {
                // SAFETY: file_icon returned an owned HICON, and the last Rc is dropping.
                let _ = unsafe { DestroyIcon(*icon) };
            }
        }
    }
}

impl Icon {
    pub(super) unsafe fn draw(&self, dc: HDC, row: &RECT, px: i32, left_pad: i32) {
        // SAFETY: the caller owns the paint DC and holds the icon alive for the frame.
        match self {
            Self::File(icon) => draw_icon(dc, *icon, row, px, Some(left_pad)),
            Self::App(Some(img)) => logo::draw(dc, img, row.left + left_pad, row.top + (row.bottom - row.top - px) / 2),
            Self::App(None) => {}
        }
    }
}

pub(super) fn trim(st: &mut Start, extra: usize) {
    if st.icons.len() + extra > 96 {
        st.icons.clear();
        logo::clear_cache();
    }
}

impl Icon {
    /// Whether `draw` draws anything.
    pub(super) fn is_drawable(&self) -> bool {
        !matches!(self, Self::App(None))
    }
}

/// A result row's icon: the shell image for apps, the file's icon for files and folders.
pub(super) unsafe fn get(hwnd: HWND, path: &str, px: i32) -> Option<Rc<Icon>> {
    // SAFETY: as for `get_with`.
    get_with(hwnd, path, px, || match path.strip_prefix(APPS_FOLDER) {
        Some(id) => Icon::App(shellimg::from_aumid(id, px)),
        None => Icon::File(file_icon(Path::new(path))),
    })
}

/// A pinned tile's icon: the shell image at the tile size for its target, the same image the
/// rows and the bar use. `App(None)` when the shell has none; the tile then draws its HICON.
pub(super) unsafe fn tile(hwnd: HWND, target: &str, px: i32) -> Option<Rc<Icon>> {
    // SAFETY: as for `get_with`.
    get_with(hwnd, target, px, || match target.strip_prefix(APPS_FOLDER) {
        Some(id) => Icon::App(shellimg::from_aumid(id, px)),
        None => Icon::App(shellimg::from_path(&resolve(target), px)),
    })
}

/// The cached icon for `path`, or a fresh one from `load`.
unsafe fn get_with(hwnd: HWND, path: &str, px: i32, load: impl FnOnce() -> Icon) -> Option<Rc<Icon>> {
    let cached = START.with(|st| {
        let st = st.borrow();
        let st = st.as_ref().filter(|st| st.win == hwnd && !st.closing)?;
        Some(st.icons.get(path).cloned())
    })?;
    if let Some(icon) = cached {
        if !matches!(icon.as_ref(), Icon::App(Some(img)) if img.px != px) {
            return Some(icon);
        }
    }
    // SAFETY: the UI thread has COM initialized. Shell calls can dispatch messages, so the
    // state borrow is released before looking up either sort of icon.
    let icon = Rc::new(load());
    START.with(|st| {
        let mut st = st.borrow_mut();
        let st = st.as_mut().filter(|st| st.win == hwnd && !st.closing)?;
        trim(st, 1);
        st.icons.insert(path.to_owned(), Rc::clone(&icon));
        Some(icon)
    })
}
