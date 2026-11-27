//! Create the Start window and its edit control.
use super::*;

/// The bar is a live owner on the UI thread.
pub(super) unsafe fn create(bar: HWND, button: RECT) -> Option<(HWND, HWND, SearchSort, Vec<String>, COLORREF)> {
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
    let Ok(hinst) = GetModuleHandleW(None) else { return None };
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
