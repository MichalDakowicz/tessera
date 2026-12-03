//! Start menu: a popup with a search box over a home view (pinned tiles, recent files, all
//! apps) and ranked results over installed apps plus user-chosen folders.
//!
//! Memory rule: everything here (window, index, icon cache) is created when the
//! menu opens and dropped when it closes. Recent files and folder scanning run on one
//! short-lived thread and post their results back.

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use super::*;
use tessera_core::SearchSort;

#[path = "start_activate.rs"]
mod start_activate;
#[path = "start_ago.rs"]
mod start_ago;
#[path = "start_all.rs"]
mod start_all;
#[path = "start_apps.rs"]
mod start_apps;
#[path = "start_click.rs"]
mod start_click;
#[path = "start_fg.rs"]
mod start_fg;
#[path = "start_footer.rs"]
mod start_footer;
#[path = "start_footer_layout.rs"]
mod start_footer_layout;
#[path = "start_home.rs"]
mod start_home;
#[path = "start_home_keys.rs"]
mod start_home_keys;
#[path = "start_home_paint.rs"]
mod start_home_paint;
#[path = "start_home_view.rs"]
mod start_home_view;
#[path = "start_icon_load.rs"]
mod start_icon_load;
#[path = "start_icons.rs"]
mod start_icons;
#[path = "start_keys.rs"]
mod start_keys;
#[path = "start_layout.rs"]
mod start_layout;
#[path = "start_look.rs"]
mod start_look;
#[path = "start_open.rs"]
mod start_open;
#[path = "start_paint.rs"]
mod start_paint;
#[path = "start_power.rs"]
mod start_power;
#[path = "start_privilege.rs"]
mod start_privilege;
#[path = "start_recent.rs"]
mod start_recent;
#[path = "start_recent_icon.rs"]
mod start_recent_icon;
#[path = "start_recent_link.rs"]
mod start_recent_link;
#[path = "start_recent_path.rs"]
mod start_recent_path;
#[path = "start_scan.rs"]
mod start_scan;
#[path = "start_scroll.rs"]
mod start_scroll;
#[path = "start_search.rs"]
mod start_search;
#[path = "start_take.rs"]
mod start_take;
#[path = "start_tiles.rs"]
mod start_tiles;
#[path = "start_tip.rs"]
mod start_tip;
#[path = "start_user.rs"]
mod start_user;
#[path = "start_user_pic.rs"]
mod start_user_pic;
#[path = "start_window.rs"]
mod start_window;

pub(crate) use start_footer::sync as sync_footer;
use start_footer_layout::*;
use start_layout::*;
pub(crate) use start_look::{apply_material, field_colours, retheme};
use start_look::{pick, StartLook};
use start_search::Entry;
use start_window::start_proc;

const START_CLASS: PCWSTR = w!("TesseraStart");
pub(crate) const WM_START_FILES: u32 = WM_APP + 2;
const WM_START_KEY: u32 = WM_APP + 3;
/// Load the shell images of the tiles on screen that the cache lacks, outside `WM_PAINT`.
const WM_START_ICONS: u32 = WM_APP + 4;
/// Take back an activation lost right after opening to no user input (see `start_fg`).
const WM_START_RECLAIM: u32 = WM_APP + 5;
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
    /// Arrow keys or Tab moved the selection since the menu opened or the query last changed:
    /// only then does the selected item get the focus ring, as in Windows.
    keyed: bool,
    hover: Option<usize>,
    /// How far the home view is scrolled, in px, and the wheel delta below one pixel. Reset on
    /// open.
    scroll: i32,
    wheel: i32,
    /// "Show all" expanded the pinned tiles.
    expanded: bool,
    /// Recent files for "Recommended", from the scan thread; `recent_ready` once they arrived.
    recent: Vec<start_recent::Recent>,
    recent_ready: bool,
    /// Windows shows recent files in Start (`Start_TrackDocs`), read on open. When it does not,
    /// the Recommended section is left out and All moves up.
    recent_on: bool,
    /// The All list over `index`, rebuilt as scan batches arrive.
    all: Vec<start_home::Line>,
    /// Footer buttons under the mouse, pressed, and holding the keyboard selection. While
    /// `foot_sel` is set, Enter acts on it instead of `sel`.
    foot_hover: Option<Foot>,
    press: Option<Press>,
    foot_sel: Option<Foot>,
    /// The signed-in account for the footer (name and picture), `None` when
    /// `start.show_account` was off at open. Freed on close.
    account: Option<start_user::Account>,
    /// The resolved popover style, its fonts and the edit brush, freed on close.
    look: StartLook,
    icons: start_icons::Cache,
    row_subtitle: String,
    /// A `WM_START_ICONS` is posted and not handled yet.
    icons_pending: bool,
    sort: SearchSort,
    scanning: bool,
    closing: bool,
    /// Batches are only retained while the menu or its scan worker is alive.
    scan: start_scan::Results,
    cancel: Arc<AtomicBool>,
    /// The app that was foreground when the menu opened (never tessera's own), or null.
    prev: focus::Saved,
    /// Opening and stolen-activation state for `WM_ACTIVATE` (see `start_fg`).
    guard: start_fg::Guard,
}

thread_local! {
    static START: RefCell<Option<Start>> = const { RefCell::new(None) };
}

/// Register the Start window class, with `CS_DROPSHADOW` when the default popover style asks
/// for the system shadow (soft and rounded once DWM rounds the window).
pub fn register(hinst: HINSTANCE) -> Result<()> {
    let shadow = tessera_core::def(Default::default()).flags.dwm_shadow;
    unsafe {
        let wc = WNDCLASSW {
            style: if shadow { CS_DROPSHADOW } else { WNDCLASS_STYLES(0) },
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

/// The menu is open and not on its way out: a Start click now closes it. A menu fading out
/// counts as closed, so a click during the fade opens a new one.
pub fn is_open() -> bool {
    START.with(|s| s.borrow().as_ref().is_some_and(|st| !st.closing))
}

/// End a close fade now: the menu window still fading out is destroyed. No borrow is held
/// across `DestroyWindow`.
unsafe fn finish_fade() {
    let fading = START.with(|st| st.borrow().as_ref().filter(|st| st.closing).map(|st| st.win));
    if let Some(win) = fading {
        let _ = DestroyWindow(win);
    }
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
    finish_fade();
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
        // A close the user asked for fades out; the window goes on its last frame.
        let fade = matches!(why, focus::Close::Cancel | focus::Close::Launch | focus::Close::Activated(_));
        if !fade || !popover::motion::close(hwnd) {
            let _ = DestroyWindow(hwnd);
        }
    }
}

/// The menu's edit for painting, also while the menu fades out.
fn paint_edit(hwnd: HWND) -> Option<HWND> {
    START.with(|st| st.borrow().as_ref().filter(|st| st.win == hwnd).map(|st| st.edit))
}

fn menu_edit(hwnd: HWND) -> Option<HWND> {
    START.with(|st| st.borrow().as_ref().filter(|st| st.win == hwnd && !st.closing).map(|st| st.edit))
}

/// The pins changed to `len` tiles: pull the scroll offset back into range for the menu's
/// current geometry and, while the home view is shown, drop a selection or hover past its end.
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
            let h = start_home::of(st, len, &c, &m);
            st.scroll = st.scroll.clamp(0, h.max_scroll());
            if !searching {
                st.sel = st.sel.filter(|&i| i < h.len());
                st.hover = None;
            }
        }
    });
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
