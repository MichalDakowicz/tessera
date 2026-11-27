//! Start menu: a popup with a search box, a pinned tile grid, and ranked
//! results over installed apps plus user-chosen folders.
//!
//! Memory rule: everything here (window, index, icon cache) is created when the
//! menu opens and dropped when it closes. Folder scanning runs on one
//! short-lived thread and posts its result back.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use super::*;
use tessera_core::SearchSort;

#[path = "start_apps.rs"]
mod start_apps;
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
#[path = "start_window.rs"]
mod start_window;

use start_footer_layout::*;
use start_layout::*;
use start_search::Entry;
use start_window::start_proc;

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
    icons: HashMap<String, Rc<start_icons::Icon>>,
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
    static SUPPRESS_PRESS: Cell<bool> = const { Cell::new(false) };
    /// `GetTickCount64` when the menu last closed because it lost activation.
    static FOCUS_LOSS_CLOSE: Cell<Option<u64>> = const { Cell::new(None) };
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

/// A Start press within this long of a focus-loss close is the press that caused it.
const FOCUS_LOSS_WINDOW_MS: u64 = 250;

/// Whether a press at `now` follows a focus-loss close at `closed_at`. Both are read from
/// the same live clock (`GetTickCount64`), never `GetMessageTime`: the close runs inside a
/// sent WM_ACTIVATE, where the message time is that of whatever was last posted, which can
/// be seconds old. A close stamped after the press (clock granularity) still counts.
fn just_lost_focus(closed_at: Option<u64>, now: u64) -> bool {
    closed_at.is_some_and(|tick| now.saturating_sub(tick) < FOCUS_LOSS_WINDOW_MS)
}

pub(crate) unsafe fn start_press(is_start: bool) {
    SUPPRESS_PRESS.set(is_start && just_lost_focus(FOCUS_LOSS_CLOSE.take(), GetTickCount64()));
}

pub(crate) fn suppress_release() -> bool {
    SUPPRESS_PRESS.replace(false)
}

pub unsafe fn toggle_menu(bar: HWND, button: RECT) {
    let open = START.with(|st| st.borrow().as_ref().map(|st| st.win));
    // SAFETY: the live menu belongs to this thread and the state borrow has ended.
    if let Some(win) = open {
        dismiss(win, focus::Close::Cancel);
    } else {
        start_open::show(bar, button);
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
            FOCUS_LOSS_CLOSE.set(Some(GetTickCount64()));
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
pub(crate) unsafe fn clamp_tiles(len: usize) {
    let Some((win, edit)) = START.with(|st| st.borrow().as_ref().map(|st| (st.win, st.edit))) else { return };
    // SAFETY: the menu's windows belong to this thread; no borrow is held across the reads.
    let searching = is_searching(edit);
    let c = client_rect(win);
    let m = STATE.with(|s| metrics(&s.borrow()));
    START.with(|st| {
        if let Some(st) = st.borrow_mut().as_mut() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_start_press_just_after_focus_loss() {
        assert!(!just_lost_focus(None, 0));
        assert!(just_lost_focus(Some(0), 0));
        assert!(just_lost_focus(Some(500), 749));
        assert!(!just_lost_focus(Some(500), 750));
    }

    /// The close runs in a sent WM_ACTIVATE while the press is still being delivered, so it
    /// happens a few ms before the bar sees WM_LBUTTONDOWN. Stamped from the live clock it
    /// suppresses the release; the message time there was the last posted message's, often
    /// seconds old, which is why the menu used to reopen.
    #[test]
    fn sent_activation_close_is_stamped_from_the_live_clock() {
        let press = 90_000u64;
        let close_live = press - 3;
        assert!(just_lost_focus(Some(close_live), press));
        let close_stale_message_time = press - 4_000;
        assert!(!just_lost_focus(Some(close_stale_message_time), press));
    }

    #[test]
    fn close_stamped_after_press_still_suppresses() {
        // Tick granularity can put the close a tick after the press stamp.
        assert!(just_lost_focus(Some(1_016), 1_000));
        // An old close never suppresses a later, unrelated press.
        assert!(!just_lost_focus(Some(1_000), 10_000));
    }
}
