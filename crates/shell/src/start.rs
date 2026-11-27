//! Start menu: a popup with a search box, a pinned tile grid, and ranked
//! results over installed apps plus user-chosen folders.
//!
//! Memory rule: everything here (window, index, icon cache) is created when the
//! menu opens and dropped when it closes. Folder scanning runs on one
//! short-lived thread and posts its result back.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use super::*;
use tessera_core::SearchSort;
use windows::Win32::UI::Shell::SetWindowSubclass;

#[path = "start_layout.rs"]
mod start_layout;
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
const WM_START_FILES: u32 = WM_APP + 2;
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
    let (w, h, edge, sort, paths, font, bg, border) = STATE.with(|s| {
        let s = s.borrow();
        (
            sc(&s, 560),
            sc(&s, 660),
            s.cfg.taskbar.position,
            s.cfg.search.sort,
            if s.cfg.search.enabled { s.cfg.search.index_paths.clone() } else { vec![] },
            s.font,
            rgb(field_bg(&s.pal)),
            // Under glass the border is drawn into the frame instead (see `material::spec`).
            if material::alpha_on(&s, false) { WINDOW_STYLE(0) } else { WS_BORDER },
        )
    });
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let (x, y) = match edge {
        Edge::Bottom => (button.left, button.top - h),
        Edge::Top => (button.left, button.bottom),
        Edge::Left => (button.right, button.bottom - h),
        Edge::Right => (button.left - w, button.bottom - h),
    };
    let (x, y) = (x.clamp(0, (sw - w).max(0)), y.clamp(0, (sh - h).max(0)));
    let Ok(hinst) = GetModuleHandleW(None) else { return };
    let Ok(win) = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        START_CLASS,
        w!(""),
        WS_POPUP | WS_CLIPCHILDREN | border,
        x,
        y,
        w,
        h,
        Some(bar),
        None,
        Some(hinst.into()),
        None,
    ) else {
        return;
    };

    let (m, pad_x) = STATE.with(|s| {
        let s = s.borrow();
        (metrics(&s), sc(&s, 10))
    });
    let at = edit_pos(&field_rect(&client_rect(win), &m), line_height(font), pad_x);
    let Ok(edit) = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("EDIT"),
        w!(""),
        WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0x80), // ES_AUTOHSCROLL
        at.left,
        at.top,
        at.right - at.left,
        at.bottom - at.top,
        Some(win),
        None,
        Some(hinst.into()),
        None,
    ) else {
        let _ = DestroyWindow(win);
        return;
    };
    SendMessageW(edit, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
    // Always open on an empty box, before the subclass can react to it.
    let _ = SetWindowTextW(edit, w!(""));
    let _ = SetWindowSubclass(edit, Some(edit_proc), 1, win.0 as usize);
    start_edit::init();

    let scanning = !paths.is_empty();
    let files = Arc::new(Mutex::new(None));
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
        });
    });
    if scanning {
        let h = win.0 as isize;
        std::thread::spawn(move || {
            let found = scan_files(paths);
            if let Ok(mut slot) = files.lock() {
                *slot = Some(found);
            }
            // If the menu is gone the post fails or is dropped; the list goes with the last Arc.
            let _ = PostMessageW(Some(HWND(h as *mut c_void)), WM_START_FILES, WPARAM(0), LPARAM(0));
        });
    }
    material::apply(win, false);
    let _ = ShowWindow(win, SW_SHOW);
    let _ = SetForegroundWindow(win);
    let _ = SetFocus(Some(edit));
}
