//! Open-window tracking: icons, titles, eligibility, rescans, and grouping under pins.

use super::*;

/// Whether a window belongs to a pin: same exe, or same packaged-app id.
pub(crate) fn same_app(p: &Pin, w: &Win) -> bool {
    (!p.exe.is_empty() && p.exe == w.exe)
        || p.aumid.as_deref().zip(w.aumid.as_deref()).is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
}

pub(crate) fn pin_wins(s: &State, pin: usize) -> Vec<usize> {
    (0..s.wins.len()).filter(|&i| same_app(&s.pins[pin], &s.wins[i])).collect()
}

pub(crate) fn pinned_exe(s: &State, w: &Win) -> bool {
    s.pins.iter().any(|p| same_app(p, w))
}

/// Key that makes windows share one button: the packaged-app id, else the exe.
pub(crate) fn app_key(w: &Win) -> String {
    match (&w.aumid, w.exe.is_empty()) {
        (Some(a), _) => a.to_lowercase(),
        (None, false) => w.exe.clone(),
        (None, true) => format!("hwnd:{}", w.hwnd.0 as usize),
    }
}

/// Windows that are not under a pin, grouped by app in order of first appearance.
/// Each group is the indices into `s.wins`.
pub(crate) fn groups(s: &State) -> Vec<Vec<usize>> {
    let mut keys: Vec<String> = vec![];
    let mut out: Vec<Vec<usize>> = vec![];
    for (i, w) in s.wins.iter().enumerate() {
        if pinned_exe(s, w) {
            continue;
        }
        let k = app_key(w);
        match keys.iter().position(|x| *x == k) {
            Some(g) => out[g].push(i),
            None => {
                keys.push(k);
                out.push(vec![i]);
            }
        }
    }
    out
}

/// Window groups and the windows under each pin, worked out once per paint or hit test.
pub(crate) struct Groups {
    /// Unpinned windows by app, as `groups` returns them.
    pub grp: Vec<Vec<usize>>,
    /// Windows under each pin, as `pin_wins` returns them.
    pub pins: Vec<Vec<usize>>,
}

impl Groups {
    pub(crate) fn of(s: &State) -> Self {
        Groups { grp: groups(s), pins: (0..s.pins.len()).map(|p| pin_wins(s, p)).collect() }
    }

    /// The windows behind a bar button: a group's, or a pin's running ones.
    pub(crate) fn of_kind(&self, kind: Kind) -> &[usize] {
        let ws = match kind {
            Kind::Win(g) => self.grp.get(g),
            Kind::Pin(p) => self.pins.get(p),
            _ => None,
        };
        ws.map_or(&[], |v| &v[..])
    }
}

/// The windows of the unpinned group that holds `h`, or just `h` when it is in none.
pub(crate) fn group_hwnds(s: &State, h: HWND) -> Vec<HWND> {
    let Some(j) = s.wins.iter().position(|w| w.hwnd == h) else { return vec![] };
    let grp = groups(s).into_iter().find(|g| g.contains(&j));
    grp.map_or_else(|| vec![h], |g| g.iter().map(|&k| s.wins[k].hwnd).collect())
}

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

pub(crate) unsafe fn window_title(h: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = GetWindowTextW(h, &mut buf);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Width of `text` in `font`, px. Measured on a screen DC; nothing is drawn or pumped.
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

pub(crate) unsafe extern "system" fn enum_cb(h: HWND, lparam: LPARAM) -> BOOL {
    (*(lparam.0 as *mut Vec<HWND>)).push(h);
    TRUE
}

/// The window's shell image at `px`, from its AppUserModelID, else its exe.
/// The UWP frame host's own exe icon would be wrong, so those keep the window icon.
pub(crate) unsafe fn win_img(path: &str, exe: &str, aumid: Option<&str>, px: i32) -> Option<logo::Img> {
    aumid.and_then(|a| shellimg::from_aumid(a, px)).or_else(|| {
        if path.is_empty() || exe == "applicationframehost.exe" {
            None
        } else {
            shellimg::from_path(Path::new(path), px)
        }
    })
}

pub(crate) unsafe fn make_win(h: HWND) -> Win {
    let path = window_exe_path(h);
    let exe = file_name_lower(Path::new(&path));
    let (px, font) = STATE.with(|s| (icon_px(&s.borrow()), s.borrow().font));
    // Same source as the Windows taskbar: the app's AppUserModelID, else its exe.
    let aumid = shellimg::window_aumid(h).or_else(|| shellimg::process_aumid(h));
    let img = win_img(&path, &exe, aumid.as_deref(), px);
    let title = window_title(h);
    let title_px = text_px(font, &title);
    Win { hwnd: h, title, exe, icon: window_icon(h), img, aumid, path, title_px }
}

/// Re-render the images of the open windows at `px`; the old bitmaps are freed
/// when replaced. The state is not borrowed while the shell is asked for images.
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
pub(crate) unsafe fn rescan(own: HWND) {
    logo::clear_cache();
    let mut all: Vec<HWND> = vec![];
    let _ = EnumWindows(Some(enum_cb), LPARAM(&mut all as *mut Vec<HWND> as isize));
    let found: Vec<HWND> = all.into_iter().filter(|&h| eligible(h, own)).collect();
    let old = STATE.with(|s| std::mem::take(&mut s.borrow_mut().wins));
    let mut new: Vec<Win> = old.into_iter().filter(|w| found.contains(&w.hwnd)).collect();
    for h in found {
        if !new.iter().any(|w| w.hwnd == h) {
            new.push(make_win(h));
        }
    }
    STATE.with(|s| s.borrow_mut().wins = new);
    let _ = InvalidateRect(Some(own), None, false);
}

/// A window asked for a redraw (HSHELL_REDRAW, sent often, e.g. on every title change).
/// The bar repaints only when something it shows changed: the icon, or the title when buttons
/// show titles. An open popup that lists the window repaints when either changed.
pub(crate) unsafe fn refresh_window(own: HWND, h: HWND) {
    let (title, icon) = (window_title(h), window_icon(h));
    let (icon_new, title_new, labels, in_popup) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let labels = s.cfg.taskbar.labels == Labels::Titles;
        let in_popup = s.popup_wins.contains(&h);
        let font = s.font;
        let Some(w) = s.wins.iter_mut().find(|w| w.hwnd == h) else { return (false, false, labels, in_popup) };
        let title_new = w.title != title;
        if title_new {
            // Measuring on a screen DC pumps no messages, so holding the borrow is fine.
            w.title_px = text_px(font, &title);
            w.title = title;
        }
        (std::mem::replace(&mut w.icon, icon) != icon, title_new, labels, in_popup)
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
