//! Start menu: a popup with a search box, a pinned tile grid, and ranked
//! results over installed apps plus user-chosen folders.
//!
//! Memory rule: everything here (window, index, icon cache) is created when the
//! menu opens and dropped when it closes. Folder scanning runs on one
//! short-lived thread and posts its result back.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::*;
use tessera_core::SearchSort;
use windows::Win32::UI::Shell::SetWindowSubclass;

#[path = "start_layout.rs"]
mod start_layout;
#[path = "start_open.rs"]
mod start_open;
#[path = "start_paint.rs"]
mod start_paint;
#[path = "start_search.rs"]
mod start_search;
#[path = "start_window.rs"]
mod start_window;

use start_layout::*;
use start_search::{scan_apps, scan_files, Entry};
use start_window::{edit_proc, start_proc};

const START_CLASS: PCWSTR = w!("TesseraStart");
pub(crate) const WM_START_FILES: u32 = WM_APP + 2;
const WM_START_KEY: u32 = WM_APP + 3;
const WM_CTLCOLOREDIT: u32 = 0x0133;
const EN_CHANGE: usize = 0x0300;
const EM_SETSEL: u32 = 0x00B1;
pub(crate) const SEARCH_HINT: &str = "Search apps, files and folders";

struct Start {
    win: HWND,
    edit: HWND,
    index: Vec<Entry>,
    results: Vec<usize>,
    sel: usize,
    hover: Option<usize>,
    icons: HashMap<String, HICON>,
    brush: HBRUSH,
    sort: SearchSort,
    scanning: bool,
    /// Where the folder scan leaves its result before posting `WM_START_FILES`. Shared with the
    /// scan thread, so the list is freed with whichever side lets go last, even if the menu
    /// closes before the notice arrives.
    files: Arc<Mutex<Option<Vec<Entry>>>>,
    cancel: Arc<AtomicBool>,
}

thread_local! {
    static START: RefCell<Option<Start>> = const { RefCell::new(None) };
}

pub fn register(hinst: HINSTANCE) -> Result<()> {
    unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(start_proc),
            hInstance: hinst,
            lpszClassName: START_CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);
    }
    Ok(())
}

pub fn is_open() -> bool {
    START.with(|s| s.borrow().is_some())
}

/// Close the Start window on its UI thread. DestroyWindow dispatches with no state borrowed.
pub(crate) unsafe fn close() {
    let win = START.with(|s| s.borrow().as_ref().map(|s| s.win));
    if let Some(win) = win {
        let _ = DestroyWindow(win);
    }
}

/// Re-apply the backdrop to the open Start menu, if any (config or theme changed).
pub unsafe fn apply_material() {
    let h = START.with(|st| st.borrow().as_ref().map(|st| st.win));
    if let Some(h) = h {
        material::apply(h, false);
    }
}

/// The search field fill: the raised face colour, a step off the panel so the box reads as a
/// field next to its `face_edge` outline.
pub(crate) fn field_bg(p: &Palette) -> u32 {
    p.active
}

/// The palette changed: give the edit control a brush in the new colour and repaint.
pub unsafe fn retheme() {
    let bg = STATE.with(|s| rgb(field_bg(&s.borrow().pal)));
    let edit = START.with(|st| {
        st.borrow_mut().as_mut().map(|st| {
            let old = std::mem::replace(&mut st.brush, CreateSolidBrush(bg));
            let _ = DeleteObject(old.into());
            st.edit
        })
    });
    if let Some(edit) = edit {
        let _ = InvalidateRect(Some(edit), None, true);
        if let Ok(win) = GetParent(edit) {
            let _ = InvalidateRect(Some(win), None, false);
        }
    }
}

/// Drop the icon cache when `extra` more icons would push it past its bound. Done before a frame
/// loads its rows, so an icon already loaded for the frame is never destroyed under it.
unsafe fn trim_icons(st: &mut Start, extra: usize) {
    if st.icons.len() + extra > 96 {
        for (_, h) in st.icons.drain() {
            if !h.is_invalid() {
                let _ = DestroyIcon(h);
            }
        }
        logo::clear_cache();
    }
}

unsafe fn icon_for(st: &mut Start, path: &str) -> HICON {
    trim_icons(st, 0);
    *st.icons.entry(path.to_string()).or_insert_with(|| file_icon(Path::new(path)))
}

fn is_searching(edit: HWND) -> bool {
    unsafe { GetWindowTextLengthW(edit) > 0 }
}

/// The whole query; one small allocation per keystroke, only while the menu is open.
fn edit_text(edit: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(edit).max(0) as usize;
        let mut buf = vec![0u16; len + 1];
        let n = GetWindowTextW(edit, &mut buf);
        String::from_utf16_lossy(&buf[..(n.max(0) as usize).min(len)])
    }
}

// ---------------------------------------------------------------- show

pub unsafe fn show(bar: HWND, button: RECT) {
    if is_open() {
        return;
    }
    let Some((win, edit, sort, paths, bg)) = start_open::create(bar, button) else { return };
    let scanning = !paths.is_empty();
    let files = Arc::new(Mutex::new(None));
    let cancel = Arc::new(AtomicBool::new(false));
    START.with(|st| {
        *st.borrow_mut() = Some(Start {
            win,
            edit,
            index: scan_apps(),
            results: Vec::new(),
            sel: 0,
            hover: None,
            icons: HashMap::new(),
            brush: CreateSolidBrush(bg),
            sort,
            scanning,
            files: files.clone(),
            cancel: cancel.clone(),
        });
    });
    if scanning {
        let h = bar.0 as isize;
        std::thread::spawn(move || {
            let Some(found) = scan_files(paths, &cancel) else { return };
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            if let Ok(mut slot) = files.lock() {
                *slot = Some(found);
            }
            // The resident bar forwards the notice to the current menu, if any.
            let _ = PostMessageW(Some(HWND(h as *mut c_void)), WM_START_FILES, WPARAM(0), LPARAM(0));
        });
    }
    material::apply(win, false);
    let _ = ShowWindow(win, SW_SHOW);
    let _ = SetForegroundWindow(win);
    let _ = SetFocus(Some(edit));
}

/// Forward a scan notice from the resident bar, without holding a Start borrow.
pub(crate) unsafe fn files_ready() {
    let win = START.with(|st| st.borrow().as_ref().map(|st| st.win));
    if let Some(win) = win {
        SendMessageW(win, WM_START_FILES, None, None);
    }
}
