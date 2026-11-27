//! Start menu: a popup with a search box, a pinned tile grid, and ranked
//! results over installed apps plus user-chosen folders.
//!
//! Memory rule: everything here (window, index, icon cache) is created when the
//! menu opens and dropped when it closes. Folder scanning runs on one
//! short-lived thread and posts its result back.

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use super::*;
use tessera_core::SearchSort;

#[path = "start_apps.rs"]
mod start_apps;
#[path = "start_click.rs"]
mod start_click;
#[path = "start_footer.rs"]
mod start_footer;
#[path = "start_footer_layout.rs"]
mod start_footer_layout;
#[path = "start_icons.rs"]
mod start_icons;
#[path = "start_keys.rs"]
mod start_keys;
#[path = "start_layout.rs"]
mod start_layout;
#[path = "start_open.rs"]
mod start_open;
#[path = "start_paint.rs"]
mod start_paint;
#[path = "start_power.rs"]
mod start_power;
#[path = "start_privilege.rs"]
mod start_privilege;
#[path = "start_scan.rs"]
mod start_scan;
#[path = "start_scroll.rs"]
mod start_scroll;
#[path = "start_search.rs"]
mod start_search;
#[path = "start_tiles.rs"]
mod start_tiles;
#[path = "start_window.rs"]
mod start_window;

use start_footer_layout::*;
use start_layout::*;
use start_search::Entry;
use start_window::start_proc;

const START_CLASS: PCWSTR = w!("TesseraStart");
pub(crate) const WM_START_FILES: u32 = WM_APP + 2;
const WM_START_KEY: u32 = WM_APP + 3;
/// Load the shell images of the tiles on screen that the cache lacks, outside `WM_PAINT`.
const WM_START_ICONS: u32 = WM_APP + 4;
const WM_CTLCOLOREDIT: u32 = 0x0133;
const EN_CHANGE: usize = 0x0300;
const EM_SETSEL: u32 = 0x00B1;
pub(crate) const SEARCH_HINT: &str = "Search apps, files and folders";

struct Start {
    win: HWND,
    edit: HWND,
    index: Vec<Entry>,
    results: Vec<usize>,
    sel: Option<usize>,
    hover: Option<usize>,
    /// First pinned-tile row on screen, and the wheel delta below one notch. Reset on open.
    top: usize,
    wheel: i32,
    /// Footer buttons under the mouse, pressed, and holding the keyboard selection. While
    /// `foot_sel` is set, Enter acts on it instead of `sel`.
    foot_hover: Option<Foot>,
    press: Option<Press>,
    foot_sel: Option<Foot>,
    /// Icon font for the footer glyphs, deleted on close.
    glyph: HFONT,
    icons: start_icons::Cache,
    row_subtitle: String,
    /// A `WM_START_ICONS` is posted and not handled yet.
    icons_pending: bool,
    brush: HBRUSH,
    sort: SearchSort,
    scanning: bool,
    closing: bool,
    /// Batches are only retained while the menu or its scan worker is alive.
    scan: start_scan::Results,
    cancel: Arc<AtomicBool>,
    /// The app that was foreground when the menu opened (never tessera's own), or null.
    prev: focus::Saved,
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

pub(crate) use start_click::{
    cancel as start_cancel, mouse_activate as start_mouse_activate, press as start_press, release as start_release,
    Act as StartAct,
};

/// Open the menu at `button` unless it is open already.
pub unsafe fn open_menu(bar: HWND, button: RECT) {
    start_open::show(bar, button);
}

/// Close the menu if it is open, as Escape does.
pub unsafe fn close_menu() {
    close_open(focus::Close::Cancel);
}

/// Close a menu whose anchor or fonts are changing, without transferring focus.
pub(crate) unsafe fn close_for_geometry() {
    close_open(focus::Close::GeometryChanged);
}

unsafe fn close_open(why: focus::Close) {
    let open = START.with(|st| st.borrow().as_ref().map(|st| st.win));
    // SAFETY: the live menu belongs to this thread and the state borrow has ended.
    if let Some(win) = open {
        dismiss(win, why);
    }
}

/// Close the menu for `why`. A close that launched nothing hands the foreground back to the
/// app that had it before the menu opened (see `focus::should_restore`).
unsafe fn dismiss(hwnd: HWND, why: focus::Close) {
    let prev = START.with(|st| {
        let mut st = st.borrow_mut();
        let st = st.as_mut().filter(|st| st.win == hwnd && !st.closing)?;
        st.closing = true;
        Some(st.prev)
    });
    // SAFETY: the menu belongs to this thread. The borrow is over and closing guards re-entry,
    // so the WM_ACTIVATE that SetForegroundWindow sends here closes nothing twice.
    if let Some(prev) = prev {
        if matches!(why, focus::Close::Activated(_)) {
            start_click::lost_activation(GetWindow(hwnd, GW_OWNER).unwrap_or_default());
        }
        // While the menu is still foreground, so Windows lets the hand-back through.
        focus::hand_back(prev, why);
        let _ = DestroyWindow(hwnd);
    }
}

fn menu_edit(hwnd: HWND) -> Option<HWND> {
    START.with(|st| st.borrow().as_ref().filter(|st| st.win == hwnd && !st.closing).map(|st| st.edit))
}

/// The pins changed to `len` tiles: pull the scroll offset back into range for the menu's
/// current geometry (searching or not, so the grid is right when the query is cleared) and,
/// while the tiles are shown, the selection onto a tile that still exists.
pub(crate) unsafe fn clamp_tiles(len: usize, targets_changed: bool) {
    let Some((win, edit)) = START.with(|st| st.borrow().as_ref().map(|st| (st.win, st.edit))) else { return };
    // SAFETY: the menu's windows belong to this thread; no borrow is held across the reads.
    let searching = is_searching(edit);
    let c = client_rect(win);
    let m = STATE.with(|s| metrics(&s.borrow()));
    START.with(|st| {
        if let Some(st) = st.borrow_mut().as_mut() {
            if targets_changed {
                st.icons[start_icons::Size::Tile as usize] = HashMap::new();
            }
            st.top = tile_top(st.top, len, &c, &m);
            if !searching {
                st.sel = st.sel.and_then(|i| len.checked_sub(1).map(|last| i.min(last)));
                st.hover = None;
            }
        }
    });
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

/// Forward a scan notice from the resident bar, without holding a Start borrow.
pub(crate) unsafe fn files_ready() {
    let win = START.with(|st| st.borrow().as_ref().filter(|st| !st.closing).map(|st| st.win));
    if let Some(win) = win {
        SendMessageW(win, WM_START_FILES, None, None);
    }
}
