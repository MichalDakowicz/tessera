//! Open-window tracking: icons, titles, eligibility, rescans and redraws.

use super::*;

/// # Safety
///
/// `h` is a window handle (stale handles fail gracefully) and no `STATE` borrow is held across
/// `SendMessageTimeoutW`.
pub(crate) unsafe fn window_icon(h: HWND) -> HICON {
    for kind in [1usize, 2, 0] {
        let mut r = 0usize;
        let ok = SendMessageTimeoutW(h, WM_GETICON, WPARAM(kind), LPARAM(0), SMTO_ABORTIFHUNG, 50, Some(&mut r));
        if ok.0 != 0 && r != 0 {
            return HICON(r as *mut c_void);
        }
    }
    for idx in [GCLP_HICONSM, GCLP_HICON] {
        let c = GetClassLongPtrW(h, idx);
        if c != 0 {
            return HICON(c as *mut c_void);
        }
    }
    LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
}

/// # Safety
///
/// `h` is a window handle and `buf` is a live 256-`u16` stack buffer for `GetWindowTextW`.
pub(crate) unsafe fn window_title(h: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = GetWindowTextW(h, &mut buf);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Width of `text` in `font`, px. Measured on a screen DC; nothing is drawn or pumped.
///
/// # Safety
///
/// `font` must be a live `HFONT` (or null); it is selected out of the screen DC before `ReleaseDC`.
pub(crate) unsafe fn text_px(font: HFONT, text: &str) -> i32 {
    let t: Vec<u16> = text.encode_utf16().collect();
    let dc = GetDC(None);
    let old = SelectObject(dc, font.into());
    let mut size = SIZE::default();
    let _ = GetTextExtentPoint32W(dc, &t, &mut size);
    SelectObject(dc, old);
    ReleaseDC(None, dc);
    size.cx
}

/// `h` belongs to tessera itself (bar, popup, Start menu, its menus). Those never count as the
/// active application: clicks on them must still see the app that was active before.
///
/// # Safety
///
/// `h` is a window handle; stale or null handles leave `pid` at 0.
pub(crate) unsafe fn own_window(h: HWND) -> bool {
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, Some(&mut pid));
    pid != 0 && pid == GetCurrentProcessId()
}

/// # Safety
///
/// `h` is a window handle; `proc` is closed before returning and `buf` holds `len` `u16`s.
pub(crate) unsafe fn window_exe_path(h: HWND) -> String {
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, Some(&mut pid));
    let Ok(proc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
        return String::new();
    };
    let mut buf = [0u16; 520];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(proc, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
    let _ = CloseHandle(proc);
    if ok {
        String::from_utf16_lossy(&buf[..len as usize])
    } else {
        String::new()
    }
}

/// # Safety
///
/// `h` and `own` are window handles; `cloaked` is a live 4-byte `u32` for `DwmGetWindowAttribute`.
pub(crate) unsafe fn eligible(h: HWND, own: HWND) -> bool {
    if h == own || !IsWindowVisible(h).as_bool() {
        return false;
    }
    let no_owner = GetWindow(h, GW_OWNER).map(|o| o.0.is_null()).unwrap_or(true);
    let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
    let tool = ex & WS_EX_TOOLWINDOW.0 != 0;
    let app = ex & WS_EX_APPWINDOW.0 != 0;
    if tool && !app || (!no_owner && !app) {
        return false;
    }
    let mut cloaked = 0u32;
    let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut c_void, 4);
    cloaked == 0 && GetWindowTextLengthW(h) > 0
}

/// # Safety
///
/// `lparam` must point to a valid, unaliased `Vec<HWND>` for the duration of `EnumWindows`.
pub(crate) unsafe extern "system" fn enum_cb(h: HWND, lparam: LPARAM) -> BOOL {
    (*(lparam.0 as *mut Vec<HWND>)).push(h);
    TRUE
}

/// The window's shell image at `px`, from its AppUserModelID, else its exe.
/// The UWP frame host's own exe icon would be wrong, so those keep the window icon.
///
/// # Safety
///
/// COM and GDI+ must be initialized on the calling thread for `shellimg`.
pub(crate) unsafe fn win_img(path: &str, exe: &str, aumid: Option<&str>, px: i32) -> Option<logo::Img> {
    aumid.and_then(|a| shellimg::from_aumid(a, px)).or_else(|| {
        if path.is_empty() || exe == "applicationframehost.exe" {
            None
        } else {
            shellimg::from_path(Path::new(path), px)
        }
    })
}

/// # Safety
///
/// `h` must be an open window handle on the COM/GDI+-initialized UI thread, with no `STATE` borrow held.
pub(crate) unsafe fn make_win(h: HWND) -> Win {
    let path = window_exe_path(h);
    let exe = file_name_lower(Path::new(&path));
    let px = STATE.with(|s| icon_px(&s.borrow()));
    // Same source as the Windows taskbar: the app's AppUserModelID, else its exe.
    let aumid = shellimg::window_aumid(h).or_else(|| shellimg::process_aumid(h));
    let img = win_img(&path, &exe, aumid.as_deref(), px);
    let title = window_title(h);
    // The fonts are read last, with nothing that can pump messages before `measure`: a
    // WM_DPICHANGED handled during the shell queries above would free earlier handles.
    let fonts = STATE.with(|s| title_px::fonts(&s.borrow()));
    let title_px = title_px::measure(fonts, &title);
    Win { hwnd: h, title, exe, icon: window_icon(h), img, aumid, path, title_px }
}

/// Re-render the images of the open windows at `px`; the old bitmaps are freed
/// when replaced. The state is not borrowed while the shell is asked for images.
///
/// # Safety
///
/// COM and GDI+ must be initialized on the UI thread; no `STATE` borrow is held across `win_img`.
pub(crate) unsafe fn reimage_wins(px: i32) {
    let todo: Vec<(HWND, String, String, Option<String>)> = STATE
        .with(|s| s.borrow().wins.iter().map(|w| (w.hwnd, w.path.clone(), w.exe.clone(), w.aumid.clone())).collect());
    for (h, path, exe, aumid) in todo {
        let img = win_img(&path, &exe, aumid.as_deref(), px);
        STATE.with(|s| {
            if let Some(w) = s.borrow_mut().wins.iter_mut().find(|w| w.hwnd == h) {
                w.img = img;
            }
        });
    }
}

/// Re-sync the window list, keeping existing buttons in place.
///
/// # Safety
///
/// `own` must be the live bar window on the COM/GDI+-initialized UI thread, with no `STATE` borrow
/// held across `EnumWindows` or `make_win`.
pub(crate) unsafe fn rescan(own: HWND) {
    logo::clear_cache();
    let mut all: Vec<HWND> = vec![];
    // SAFETY: `all` is a live unaliased `Vec<HWND>` for the duration of this synchronous `EnumWindows` call.
    let _ = EnumWindows(Some(enum_cb), LPARAM(&mut all as *mut Vec<HWND> as isize));
    let found: Vec<HWND> = all.into_iter().filter(|&h| eligible(h, own)).collect();
    let old = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.invalidate_layout();
        std::mem::take(&mut s.wins)
    });
    let mut new: Vec<Win> = old.into_iter().filter(|w| found.contains(&w.hwnd)).collect();
    for h in found {
        if !new.iter().any(|w| w.hwnd == h) {
            new.push(make_win(h));
        }
    }
    // make_win can dispatch messages while the list is empty, including a paint.
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.wins = new;
        s.invalidate_layout();
    });
    let _ = InvalidateRect(Some(own), None, false);
}

/// A window asked for a redraw (HSHELL_REDRAW, sent often, e.g. on every title change).
/// The bar repaints only when something it shows changed: the icon, or the title when buttons
/// show titles. An open popup that lists the window repaints when either changed.
///
/// # Safety
///
/// `own` must be the live bar window and `h` a window handle on the UI thread, with no `STATE`
/// borrow held across `window_icon` or `popup::repaint`.
pub(crate) unsafe fn refresh_window(own: HWND, h: HWND) {
    let (title, icon) = (window_title(h), window_icon(h));
    let (icon_new, title_new, labels, in_popup) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let labels = s.cfg.taskbar.labels == Labels::Titles;
        let in_popup = s.popup_wins.contains(&h);
        let fonts = title_px::fonts(&s);
        let Some(w) = s.wins.iter_mut().find(|w| w.hwnd == h) else { return (false, false, labels, in_popup) };
        let title_new = w.title != title;
        if title_new {
            // Measuring on a screen DC pumps no messages, so holding the borrow is fine.
            w.title_px = title_px::measure(fonts, &title);
            w.title = title;
        }
        let icon_new = std::mem::replace(&mut w.icon, icon) != icon;
        if title_new {
            s.invalidate_layout();
        }
        (icon_new, title_new, labels, in_popup)
    });
    if icon_new {
        logo::clear_cache();
    }
    if icon_new || (title_new && labels) {
        let _ = InvalidateRect(Some(own), None, false);
    }
    if in_popup && (icon_new || title_new) {
        popup::repaint();
    }
}

/// # Safety
///
/// `h` and `active` are window handles; no `STATE` borrow is held across `ShowWindow` or `SetForegroundWindow`.
pub(crate) unsafe fn toggle(h: HWND, active: HWND) {
    if IsIconic(h).as_bool() {
        let _ = ShowWindow(h, SW_RESTORE);
        let _ = SetForegroundWindow(h);
    } else if h == active {
        let _ = ShowWindow(h, SW_MINIMIZE);
    } else {
        let _ = SetForegroundWindow(h);
    }
}
