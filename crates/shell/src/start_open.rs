//! Create the Start window and its edit control.
use super::*;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};

pub(super) unsafe fn show(bar: HWND, button: RECT) {
    if is_open() {
        return;
    }
    // The tip sits above the topmost band; it would cover the menu. No borrow is held.
    crate::pointer::hide_tip();
    // Before the menu exists, so the remembered window is the app the user was in.
    let prev = focus::remember();
    let Some((win, edit, sort, paths, bg)) = create(bar, button) else { return };
    let scan = Arc::new(Mutex::new(Vec::new()));
    let cancel = Arc::new(AtomicBool::new(false));
    START.with(|st| {
        *st.borrow_mut() = Some(Start {
            win,
            edit,
            index: Vec::new(),
            results: Vec::new(),
            sel: None,
            hover: None,
            top: 0,
            wheel: 0,
            foot_hover: None,
            press: None,
            foot_sel: None,
            glyph: STATE.with(|s| start_footer::glyph_font(sc(&s.borrow(), 16))),
            icons: Default::default(),
            row_subtitle: String::new(),
            icons_pending: false,
            brush: CreateSolidBrush(bg),
            sort,
            scanning: true,
            closing: false,
            scan: Arc::clone(&scan),
            cancel: Arc::clone(&cancel),
            prev,
        });
    });
    start_scan::spawn(bar, paths, scan, cancel);
    material::apply(win, false);
    let _ = ShowWindow(win, SW_SHOW);
    let _ = SetForegroundWindow(win);
    let _ = SetFocus(Some(edit));
}

/// The bar is a live owner on the UI thread.
unsafe fn create(bar: HWND, button: RECT) -> Option<(HWND, HWND, SearchSort, Vec<String>, COLORREF)> {
    let (w, h, edge, anchor, sort, paths, font, bg, border) = STATE.with(|s| {
        let s = s.borrow();
        (
            sc(&s, 560),
            sc(&s, 660),
            s.cfg.taskbar.position,
            s.cfg.taskbar.start_button,
            s.cfg.search.sort,
            if s.cfg.search.enabled { s.cfg.search.index_paths.clone() } else { vec![] },
            s.font,
            rgb(field_bg(&s.pal)),
            // Under glass the border is drawn into the frame instead (see `material::spec`).
            if material::alpha_on(&s, false) { WINDOW_STYLE(0) } else { WS_BORDER },
        )
    });
    let work = work_area(bar)?;
    let at = menu_rect(work, button, w, h, edge, anchor);
    let Ok(hinst) = GetModuleHandleW(None) else { return None };
    let Ok(win) = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        START_CLASS,
        w!(""),
        WS_POPUP | WS_CLIPCHILDREN | border,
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
        return None;
    };
    SendMessageW(edit, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
    // Always open on an empty box, before the subclass can react to it.
    let _ = SetWindowTextW(edit, w!(""));
    let _ = SetWindowSubclass(edit, Some(edit_proc), 1, win.0 as usize);
    start_edit::init();

    Some((win, edit, sort, paths, bg))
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
                VK_TAB | VK_UP | VK_DOWN | VK_RETURN | VK_ESCAPE => {}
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
