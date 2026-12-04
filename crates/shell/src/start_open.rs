//! Create the Start window and its edit control.
use super::*;
use crate::popover::placement::{place, Kind};
use tessera_core::Centre;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};

const EM_SETMARGINS: u32 = 0x00D3;
const EC_LEFTMARGIN: usize = 0x0001;
const EC_RIGHTMARGIN: usize = 0x0002;

pub(super) unsafe fn show(bar: HWND, button: RECT) {
    // A menu still fading out goes now; the click that got here asked for a new one.
    finish_fade();
    if START.with(|st| st.borrow().is_some()) {
        return;
    }
    // The tip sits above the topmost band; it would cover the menu. No borrow is held.
    crate::pointer::hide_tip();
    // Before the menu exists, so the remembered window is the app the user was in.
    let prev = focus::remember();
    let Some((win, edit, sort, paths, look, edge)) = create(bar, button) else { return };
    // The account for the footer, unless hidden: a name lookup, no messages pumped. The scan
    // thread reads its picture for an avatar `px` wide.
    // One registry value; the scan thread reads no recent files when Windows hides them.
    let recent_on = start_recent::tracking();
    let (account, avatar, recent_px, travel) = STATE.with(|s| {
        let s = s.borrow();
        let shown = s.cfg.start.show_account;
        let account = shown.then(|| start_user::load(pick(look.fonts.caption, s.font)));
        let m = metrics(&s);
        (account, shown.then_some(m.avatar), recent_on.then_some(m.row_icon), popover::animation::travel_px(s.dpi))
    });
    let scan = Arc::new(Mutex::new(Vec::new()));
    let cancel = Arc::new(AtomicBool::new(false));
    let opened_at = start_fg::now_tick();
    START.with(|st| {
        *st.borrow_mut() = Some(Start {
            win,
            edit,
            index: Vec::new(),
            results: Vec::new(),
            sel: None,
            keyed: false,
            hover: None,
            scroll: 0,
            wheel: 0,
            expanded: false,
            recent: Vec::new(),
            recent_ready: false,
            recent_on,
            all: Vec::new(),
            foot_hover: None,
            press: None,
            foot_sel: None,
            enter: Default::default(),
            account,
            look,
            icons: Default::default(),
            row_subtitle: String::new(),
            icons_pending: false,
            sort,
            scanning: true,
            closing: false,
            scan: Arc::clone(&scan),
            cancel: Arc::clone(&cancel),
            prev,
            guard: start_fg::Guard::opening(opened_at, start_fg::last_input_tick()),
        });
    });
    // Slide and fade in from the bar, unless Windows animations are off. No borrow is held.
    popover::motion::open(win, edge, travel);
    // Shown without activation, so the menu is never active in this thread alone: it becomes
    // active only as the foreground window, or the open is given up.
    let _ = ShowWindow(win, SW_SHOWNA);
    if !start_fg::bring(win, edit) {
        dismiss(win, focus::Close::Refused);
        return;
    }
    start_scan::spawn(bar, paths, recent_px, avatar, scan, cancel);
}

/// Where Start goes: the work area with its bar-side edge at the visible bar, and the placement
/// rule the style gives for the bar's alignment.
unsafe fn placement(bar: HWND, s: &State, st: &popover::Style) -> (Kind, Edge, RECT) {
    let edge = s.cfg.taskbar.position;
    let (work, mon) = work_area(bar);
    let mut bar_rect = RECT::default();
    let work = match GetWindowRect(bar, &mut bar_rect) {
        Ok(()) => popover::placement::to_visible_bar(edge, work, mon, bar_rect),
        Err(_) => work,
    };
    (start_kind(s.cfg.taskbar.start_button, st.f.start_centre), edge, work)
}

/// A centred bar centres Start on the work area, or on its button when the style says so.
fn start_kind(anchor: Anchor, centre: Centre) -> Kind {
    match (anchor, centre) {
        (Anchor::Center, Centre::Anchor) => Kind::Flyout,
        _ => Kind::Start(anchor),
    }
}

/// The bar is a live owner on the UI thread. The window is made hidden, framed by the style
/// (DWM rounding, border colour, material), then the edit goes into the search pill.
unsafe fn create(bar: HWND, button: RECT) -> Option<(HWND, HWND, SearchSort, Vec<String>, StartLook, Edge)> {
    let (mut look, sort, paths, (kind, edge, work)) = STATE.with(|s| {
        let s = s.borrow();
        let look = StartLook::new(&s);
        let paths = if s.cfg.search.enabled { s.cfg.search.index_paths.clone() } else { vec![] };
        let at = placement(bar, &s, &look.st);
        (look, s.cfg.search.sort, paths, at)
    });
    let (w, h, gap) = (look.st.m.start_w, look.st.m.start_h, look.st.m.gap);
    let at = place(kind, edge, work, button, w, h, gap);
    let Ok(hinst) = GetModuleHandleW(None) else { return None };
    let Ok(win) = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        START_CLASS,
        w!(""),
        WS_POPUP | WS_CLIPCHILDREN,
        at.left,
        at.top,
        at.right - at.left,
        at.bottom - at.top,
        Some(bar),
        None,
        Some(hinst.into()),
        None,
    ) else {
        return None;
    };
    // No borrow is held: the frame change sends messages to the (stateless) menu window.
    (look.outline, look.backdrop) = material::apply_popover(win, &look.st, look.st.c.surface);
    // `WS_BORDER` on the opaque path takes its width from the client area: grow the window so
    // the client keeps the style's size, and place it again at that size.
    let (ow, oh) = outer_size(win, at.right - at.left, at.bottom - at.top);
    if (ow, oh) != (at.right - at.left, at.bottom - at.top) {
        let at = place(kind, edge, work, button, ow, oh, gap);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        let _ = SetWindowPos(win, None, at.left, at.top, at.right - at.left, at.bottom - at.top, flags);
    }

    let (m, font) = STATE.with(|s| {
        let s = s.borrow();
        (metrics(&s), pick(look.fonts.body, s.font))
    });
    let at = edit_pos(&field_rect(&client_rect(win), &m), line_height(font), &m);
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
        return None;
    };
    SendMessageW(edit, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
    // No inner margins: the text starts where the style puts it in the pill.
    SendMessageW(edit, EM_SETMARGINS, Some(WPARAM(EC_LEFTMARGIN | EC_RIGHTMARGIN)), Some(LPARAM(0)));
    // Always open on an empty box, before the subclass can react to it.
    let _ = SetWindowTextW(edit, w!(""));
    let _ = SetWindowSubclass(edit, Some(edit_proc), 1, win.0 as usize);
    start_edit::init();

    Some((win, edit, sort, paths, look, edge))
}

/// Messages the search edit ignores once Start starts closing, so typing, IME and clicks cannot
/// land in the fading box while painting, focus loss and teardown still run.
fn edit_drops_while_closing(msg: u32) -> bool {
    const WM_CUT: u32 = 0x0300;
    const WM_PASTE: u32 = 0x0302;
    const WM_CLEAR: u32 = 0x0303;
    const WM_UNDO: u32 = 0x0304;
    const WM_IME_CHAR: u32 = 0x0286;
    const WM_IME_COMPOSITION: u32 = 0x010F;
    matches!(
        msg,
        WM_KEYFIRST..=WM_KEYLAST
            | WM_MOUSEFIRST..=WM_MOUSELAST
            | WM_IME_STARTCOMPOSITION
            | WM_IME_COMPOSITION
            | WM_IME_CHAR
            | WM_CUT
            | WM_PASTE
            | WM_CLEAR
            | WM_UNDO
            | WM_CONTEXTMENU
    )
}

unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    parent: usize,
) -> LRESULT {
    let parent = HWND(parent as *mut c_void);
    if edit_drops_while_closing(msg) && is_closing(parent) {
        return LRESULT(0);
    }
    // Before the box or the menu acts on it: newer input replaces an Enter still waiting.
    if start_enter::cancels(msg, wparam) {
        start_enter::supersede(parent);
    }
    match msg {
        WM_PAINT if start_edit::wanted() => {
            start_edit::paint(hwnd);
            return LRESULT(0);
        }
        WM_PAINT => return start_edit::paint_opaque(hwnd, wparam, lparam),
        WM_IME_STARTCOMPOSITION => start_edit::set_composing(hwnd, true),
        WM_IME_ENDCOMPOSITION => start_edit::set_composing(hwnd, false),
        WM_KEYDOWN => {
            let key = VIRTUAL_KEY(wparam.0 as u16);
            match key {
                VK_TAB | VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_RETURN | VK_ESCAPE => {}
                VK_HOME | VK_END if start_keys::home_end_to_menu(is_searching(hwnd)) => {}
                VK_LEFT | VK_RIGHT if !is_searching(hwnd) || start_keys::foot_sel().is_some() => {}
                _ => return redraw_edit(hwnd, msg, wparam, lparam),
            }
            // No state borrow is held while forwarding the key to the parent.
            SendMessageW(parent, WM_START_KEY, Some(wparam), None);
            return LRESULT(0);
        }
        // TranslateMessage also queues WM_CHAR for these keys.
        WM_CHAR if matches!(wparam.0, 0x09 | 0x0D | 0x1B) => return LRESULT(0),
        // The edit has the focus; the menu scrolls its tiles. No state borrow is held.
        WM_MOUSEWHEEL => return SendMessageW(parent, msg, Some(wparam), Some(lparam)),
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, Some(edit_proc), 1);
        }
        _ => {}
    }
    redraw_edit(hwnd, msg, wparam, lparam)
}

unsafe fn redraw_edit(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: called by the live edit subclass with the original message parameters.
    let r = DefSubclassProc(hwnd, msg, wparam, lparam);
    // The control draws typing, selection, focus and scrolling itself, outside WM_PAINT, which
    // leaves alpha 0 on the alpha path. Repaint through our own paint right away.
    if start_edit::redraws(msg, wparam) && start_edit::wanted() {
        let _ = RedrawWindow(Some(hwnd), None, None, RDW_INVALIDATE | RDW_UPDATENOW);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_centred_bar_centres_start_on_the_work_area() {
        let centre = tessera_core::WINDOWS.flags.start_centre;
        assert!(matches!(start_kind(Anchor::Center, centre), Kind::Start(Anchor::Center)));
        assert!(matches!(start_kind(Anchor::Left, centre), Kind::Start(Anchor::Left)));
        assert!(matches!(start_kind(Anchor::Center, Centre::Anchor), Kind::Flyout));
    }

    #[test]
    fn closing_edit_drops_input_but_keeps_paint_and_teardown() {
        assert!(edit_drops_while_closing(WM_KEYDOWN));
        assert!(edit_drops_while_closing(WM_CHAR));
        assert!(edit_drops_while_closing(WM_LBUTTONDOWN));
        assert!(edit_drops_while_closing(WM_MOUSEWHEEL));
        assert!(edit_drops_while_closing(WM_IME_STARTCOMPOSITION));
        assert!(edit_drops_while_closing(0x0302)); // WM_PASTE
        assert!(edit_drops_while_closing(WM_CONTEXTMENU));
        assert!(edit_drops_while_closing(0x0286)); // WM_IME_CHAR
        assert!(!edit_drops_while_closing(WM_IME_ENDCOMPOSITION));
        assert!(!edit_drops_while_closing(0x0282)); // WM_IME_NOTIFY
        assert!(!edit_drops_while_closing(WM_PAINT));
        assert!(!edit_drops_while_closing(WM_KILLFOCUS));
        assert!(!edit_drops_while_closing(WM_NCDESTROY));
    }
}
