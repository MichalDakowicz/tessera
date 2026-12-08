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
#[path = "start_enter.rs"]
mod start_enter;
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
#[path = "start_home_thumb.rs"]
mod start_home_thumb;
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
#[path = "start_tile_face.rs"]
mod start_tile_face;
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
pub(crate) use start_look::{apply_material, field_colours, own_backdrop, retheme};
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
    /// An Enter pressed during the open slide.
    enter: start_enter::Held,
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
    let shadow = tessera_core::def(&Default::default()).flags.dwm_shadow;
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
    reset as start_reset, Act as StartAct,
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

/// Whether `hwnd` is the Start menu and is already closing (including during its close fade).
pub(super) fn is_closing(hwnd: HWND) -> bool {
    START.with(|st| st.borrow().as_ref().is_some_and(|st| st.win == hwnd && st.closing))
        || popover::motion::closing(hwnd)
}

/// Whether dismissing Start for `why` should fade out. A cancel that left Start as the
/// foreground window (nothing to hand back to) destroys immediately instead of fading.
fn should_fade(why: focus::Close, still_fg: bool) -> bool {
    match why {
        focus::Close::Cancel => !still_fg,
        focus::Close::Launch | focus::Close::Activated(_) => true,
        focus::Close::GeometryChanged | focus::Close::Refused => false,
    }
}

/// Close the menu for `why`. A close that launched nothing hands the foreground back to the
/// app that had it before the menu opened (see `focus::should_restore`).
unsafe fn dismiss(hwnd: HWND, why: focus::Close) {
    dismiss_with(hwnd, why, true);
}

/// Close the menu for `why` immediately without a close fade (and destroy any fade already
/// running), so Start is gone before a confirmation dialog or blocking power call.
pub(super) unsafe fn dismiss_now(hwnd: HWND, why: focus::Close) {
    dismiss_with(hwnd, why, false);
    finish_fade();
}

unsafe fn dismiss_with(hwnd: HWND, why: focus::Close, allow_fade: bool) {
    let state = START.with(|st| {
        let mut st = st.borrow_mut();
        let st = st.as_mut().filter(|st| st.win == hwnd && !st.closing)?;
        st.closing = true;
        st.press = None;
        Some((st.prev, st.edit))
    });
    // SAFETY: the menu belongs to this thread. The borrow is over and `closing` guards
    // re-entry, so messages sent by capture, focus or foreground changes close nothing twice.
    let Some((prev, edit)) = state else { return };
    let cap = GetCapture();
    if cap == hwnd || cap == edit {
        let _ = ReleaseCapture();
    }
    if let focus::Close::Activated(taker) = why {
        start_click::lost_activation(taker == focus::Taker::Bar);
    }
    // While the menu is still foreground, so Windows lets the hand-back through.
    focus::hand_back(prev, why);
    if !START.with(|st| st.borrow().as_ref().is_some_and(|st| st.win == hwnd)) {
        return;
    }
    let focused = GetFocus();
    if focused == hwnd || focused == edit {
        let _ = SetFocus(None);
    }
    if !START.with(|st| st.borrow().as_ref().is_some_and(|st| st.win == hwnd)) {
        return;
    }
    let still_fg = GetForegroundWindow() == hwnd;
    if !allow_fade || !should_fade(why, still_fg) || !popover::motion::close(hwnd) {
        let _ = DestroyWindow(hwnd);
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

/// Handle a scan notice on the resident bar, without holding a Start borrow.
pub(crate) unsafe fn files_ready() {
    let win = START.with(|st| st.borrow().as_ref().filter(|st| !st.closing).map(|st| st.win));
    if let Some(win) = win {
        start_take::apply_ready(win);
    }
}

#[cfg(test)]
mod tests {
    use super::should_fade;
    use crate::focus::{Close, Taker};

    #[test]
    fn cancel_destroys_immediately_when_start_stays_foreground() {
        assert!(should_fade(Close::Cancel, false));
        assert!(!should_fade(Close::Cancel, true));
        assert!(should_fade(Close::Launch, true));
        assert!(should_fade(Close::Activated(Taker::Foreign), false));
        assert!(!should_fade(Close::GeometryChanged, false));
        assert!(!should_fade(Close::Refused, false));
    }
}
