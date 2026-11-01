//! tessera shell: a docked taskbar (app bar) with a start button, pinned grid
//! slots, running-window buttons and a clock.
//!
//! Efficiency rules (see PERF.md): no polling and no background threads. The
//! loop blocks in the kernel until a window message, a shell-hook event or a
//! config-file change arrives. The only timer is one tick per minute for the
//! clock.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use tessera_core::{Anchor, Config, Edge, Grid, Placement, Slot, ThemeMode};
use windows::core::{w, Result, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

mod logo;
mod shellimg;
mod winpins;
mod start;

const WM_APPBAR: u32 = WM_APP + 1;
const WM_MOUSELEAVE: u32 = 0x02A3;
const HSHELL_WINDOWCREATED: usize = 1;
const HSHELL_WINDOWDESTROYED: usize = 2;
const HSHELL_WINDOWACTIVATED: usize = 4;
const HSHELL_REDRAW: usize = 6;
const HSHELL_RUDEAPPACTIVATED: usize = 0x8004;
const CLOCK_TIMER: usize = 1;

static SHELLHOOK: AtomicU32 = AtomicU32::new(0);

struct Win {
    hwnd: HWND,
    title: String,
    /// Lowercase exe file name, used to group windows under a pinned slot.
    exe: String,
    icon: HICON,
    /// Shell image at the drawn size, preferred over `icon` on the bar.
    img: Option<logo::Img>,
    aumid: Option<String>,
    /// Full path of the exe, used to pin the window.
    path: String,
}

struct Pin {
    label: String,
    target: Option<String>,
    exe: String,
    icon: HICON,
    /// Shell image at the drawn size, preferred over `icon` on the bar.
    img: Option<logo::Img>,
    /// AppUserModelID, for packaged apps whose exe is not what runs.
    aumid: Option<String>,
    /// Index in the "Pinned" grid when tessera owns this pin.
    local: Option<usize>,
    /// Taken from the Windows taskbar, so read only here.
    synced: bool,
    /// Group slots only: items shown in the popup.
    items: Vec<Pin>,
}

struct State {
    cfg: Config,
    pins: Vec<Pin>,
    /// Tiles of the Start menu grids, with groups flattened.
    start_tiles: Vec<Pin>,
    wins: Vec<Win>,
    active: HWND,
    hover: Option<Kind>,
    /// Open group popup: (pin index, hovered row).
    popup: Option<(usize, Option<usize>)>,
    /// Index of the local pin being dragged to a new place.
    drag: Option<usize>,
    /// When non-empty the popup lists these windows instead of a group's items.
    popup_wins: Vec<HWND>,
    dpi: u32,
    font: HFONT,
    /// The Windows logo, rendered from the system SVG at the drawn size.
    start_logo: Option<logo::Logo>,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Start,
    Pin(usize),
    Win(usize),
    Clock,
}

struct Btn {
    r: RECT,
    kind: Kind,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        cfg: Config::default(),
        pins: vec![],
        start_tiles: vec![],
        wins: vec![],
        active: HWND::default(),
        hover: None,
        popup: None,
        drag: None,
        popup_wins: vec![],
        dpi: 96,
        font: HFONT::default(),
        start_logo: None,
    });
}

// ---------------------------------------------------------------- config

fn config_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("tessera")
}

fn load_config() -> Config {
    std::fs::read_to_string(config_dir().join("config.json"))
        .ok()
        .and_then(|s| Config::from_json(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn colorref(hex: &str, fallback: u32) -> COLORREF {
    let h = hex.trim_start_matches('#');
    match u32::from_str_radix(h, 16) {
        Ok(v) if h.len() == 6 => COLORREF(((v & 0xFF) << 16) | (v & 0xFF00) | (v >> 16)),
        _ => COLORREF(fallback),
    }
}

/// Resolve a bare name like `notepad.exe` through PATH so its icon can load.
fn resolve(path: &str) -> PathBuf {
    let p = Path::new(path);
    if p.components().count() > 1 || p.exists() {
        return p.to_path_buf();
    }
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|v| std::env::split_paths(&v).collect::<Vec<_>>())
        .map(|d| d.join(path))
        .find(|c| c.exists())
        .unwrap_or_else(|| p.to_path_buf())
}

fn file_name_lower(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}

unsafe fn file_icon(p: &Path) -> HICON {
    let wp = wide(&p.to_string_lossy());
    let mut info = SHFILEINFOW::default();
    SHGetFileInfoW(
        PCWSTR(wp.as_ptr()),
        FILE_FLAGS_AND_ATTRIBUTES(0),
        Some(&mut info),
        std::mem::size_of::<SHFILEINFOW>() as u32,
        SHGFI_ICON | SHGFI_LARGEICON,
    );
    info.hIcon
}

unsafe fn pin_from(s: &Slot) -> Option<Pin> {
    let px = STATE.with(|s| icon_px(&s.borrow()));
    let blank = |label: String, target: Option<String>| Pin {
        label,
        target,
        exe: String::new(),
        icon: HICON::default(),
        img: None,
        aumid: None,
        local: None,
        synced: false,
        items: vec![],
    };
    match s {
        Slot::Empty => None,
        // A packaged app pinned in Windows: no exe path, only its AppUserModelID.
        Slot::App { path, label } if path.starts_with(winpins::APPS_FOLDER) => {
            let aumid = &path[winpins::APPS_FOLDER.len()..];
            let name = label.clone().filter(|l| !l.is_empty()).unwrap_or_else(|| aumid.rsplit('!').next().unwrap_or(aumid).to_string());
            Some(Pin { aumid: Some(aumid.to_string()), img: shellimg::from_aumid(aumid, px), ..blank(name, Some(path.clone())) })
        }
        Slot::App { path, label } | Slot::Folder { path, label } => {
            let resolved = resolve(path);
            let is_app = matches!(s, Slot::App { .. });
            let is_lnk = resolved.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
            let exe = match (is_app, is_lnk) {
                (false, _) => String::new(),
                (true, true) => winpins::lnk_exe(&resolved).unwrap_or_default(),
                (true, false) => file_name_lower(&resolved),
            };
            let name = label.clone().filter(|l| !l.is_empty()).unwrap_or_else(|| {
                resolved.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone())
            });
            Some(Pin { exe, icon: file_icon(&resolved), img: shellimg::from_path(&resolved, px), ..blank(name, Some(path.clone())) })
        }
        Slot::Group { label, items } => {
            let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
            Some(Pin {
                icon: file_icon(&home),
                img: shellimg::from_path(&home, px),
                items: items.iter().filter_map(|i| pin_from(i)).collect(),
                ..blank(label.clone(), None)
            })
        }
    }
}

/// Windows pins first (when synced), then tessera's own, skipping duplicates.
unsafe fn build_pins(cfg: &Config) -> Vec<Pin> {
    let mut out: Vec<Pin> = vec![];
    if cfg.taskbar.sync_windows_pins {
        for s in winpins::read() {
            if let Some(mut p) = pin_from(&s) {
                p.synced = true;
                out.push(p);
            }
        }
    }
    let same = |a: &Pin, b: &Pin| match (&a.target, &b.target) {
        (Some(x), Some(y)) => x.eq_ignore_ascii_case(y) || (!a.exe.is_empty() && a.exe == b.exe),
        _ => false,
    };
    for g in cfg.grids.iter().filter(|g| g.placement == Placement::InTaskbar) {
        for (i, s) in g.slots.iter().enumerate() {
            if let Some(mut p) = pin_from(s) {
                if g.name == PINNED_GRID {
                    p.local = Some(i);
                }
                if p.local.is_none() || !out.iter().any(|o| same(o, &p)) {
                    out.push(p);
                }
            }
        }
    }
    out
}

unsafe fn free_pins(pins: &mut Vec<Pin>) {
    for mut p in pins.drain(..) {
        if !p.icon.is_invalid() {
            let _ = DestroyIcon(p.icon);
        }
        free_pins(&mut p.items);
    }
}

// ---------------------------------------------------------------- metrics

fn sc(s: &State, px: i32) -> i32 {
    px * s.dpi as i32 / 96
}

fn is_horizontal(e: Edge) -> bool {
    matches!(e, Edge::Top | Edge::Bottom)
}

fn cell_size(s: &State) -> i32 {
    sc(s, s.cfg.taskbar.icon_size as i32 + 16)
}

fn icon_px(s: &State) -> i32 {
    sc(s, 24)
}

/// Whether a window belongs to a pin: same exe, or same packaged-app id.
fn same_app(p: &Pin, w: &Win) -> bool {
    (!p.exe.is_empty() && p.exe == w.exe)
        || p.aumid.as_deref().zip(w.aumid.as_deref()).is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
}

fn pin_wins(s: &State, pin: usize) -> Vec<usize> {
    (0..s.wins.len()).filter(|&i| same_app(&s.pins[pin], &s.wins[i])).collect()
}

fn pinned_exe(s: &State, w: &Win) -> bool {
    s.pins.iter().any(|p| same_app(p, w))
}

/// Key that makes windows share one button: the packaged-app id, else the exe.
fn app_key(w: &Win) -> String {
    match (&w.aumid, w.exe.is_empty()) {
        (Some(a), _) => a.to_lowercase(),
        (None, false) => w.exe.clone(),
        (None, true) => format!("hwnd:{}", w.hwnd.0 as usize),
    }
}

/// Windows that are not under a pin, grouped by app in order of first appearance.
/// Each group is the indices into `s.wins`.
fn groups(s: &State) -> Vec<Vec<usize>> {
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

fn layout(c: &RECT, s: &State) -> Vec<Btn> {
    let horiz = is_horizontal(s.cfg.taskbar.position);
    let thick = cell_size(s);
    let bw = sc(s, 40);
    let gap = sc(s, 4);
    let pad = sc(s, 12);
    let mk = |pos: i32, len: i32| {
        if horiz {
            RECT { left: pos, top: 0, right: pos + len, bottom: c.bottom }
        } else {
            RECT { left: 0, top: pos, right: c.right, bottom: pos + len }
        }
    };
    let wins = groups(s);
    let n = 1 + s.pins.len() + wins.len();
    let len = n as i32 * bw + (n as i32 - 1) * gap;
    let clock_len = if horiz { sc(s, 100) } else { thick };
    let total = if horiz { c.right } else { c.bottom };
    let clock_pos = total - clock_len;
    // Left anchors the group at the start of the bar (the default); Center is the Windows 11 look.
    let mut pos = pad;
    if horiz && s.cfg.taskbar.start_button == Anchor::Center {
        pos = ((total - len) / 2).min(clock_pos - len - pad).max(pad);
    }
    let mut v = vec![Btn { r: mk(pos, bw), kind: Kind::Start }];
    pos += bw + gap;
    for i in 0..s.pins.len() {
        v.push(Btn { r: mk(pos, bw), kind: Kind::Pin(i) });
        pos += bw + gap;
    }
    for i in 0..wins.len() {
        v.push(Btn { r: mk(pos, bw), kind: Kind::Win(i) });
        pos += bw + gap;
    }
    v.push(Btn { r: mk(clock_pos, clock_len), kind: Kind::Clock });
    v
}

unsafe fn client_rect(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    let _ = GetClientRect(hwnd, &mut r);
    r
}

// ---------------------------------------------------------------- windows

unsafe fn window_icon(h: HWND) -> HICON {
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

unsafe fn window_title(h: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = GetWindowTextW(h, &mut buf);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

unsafe fn window_exe_path(h: HWND) -> String {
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

unsafe fn eligible(h: HWND, own: HWND) -> bool {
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

unsafe extern "system" fn enum_cb(h: HWND, lparam: LPARAM) -> BOOL {
    (*(lparam.0 as *mut Vec<HWND>)).push(h);
    TRUE
}

unsafe fn make_win(h: HWND) -> Win {
    let path = window_exe_path(h);
    let exe = file_name_lower(Path::new(&path));
    let px = STATE.with(|s| icon_px(&s.borrow()));
    // Same source as the Windows taskbar: the app's AppUserModelID, else its exe.
    // The UWP frame host's own exe icon would be wrong, so those keep the window icon.
    let aumid = shellimg::window_aumid(h).or_else(|| shellimg::process_aumid(h));
    let img = aumid.as_deref().and_then(|a| shellimg::from_aumid(a, px)).or_else(|| {
        if path.is_empty() || exe == "applicationframehost.exe" {
            None
        } else {
            shellimg::from_path(Path::new(&path), px)
        }
    });
    Win { hwnd: h, title: window_title(h), exe, icon: window_icon(h), img, aumid, path }
}

/// Re-sync the window list, keeping existing buttons in place.
unsafe fn rescan(own: HWND) {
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

unsafe fn refresh_window(own: HWND, h: HWND) {
    let (title, icon) = (window_title(h), window_icon(h));
    let changed = STATE.with(|s| {
        s.borrow_mut().wins.iter_mut().find(|w| w.hwnd == h).is_some_and(|w| {
            w.title = title;
            std::mem::replace(&mut w.icon, icon) != icon
        })
    });
    if changed {
        logo::clear_cache();
    }
    let _ = InvalidateRect(Some(own), None, false);
}

unsafe fn toggle(h: HWND, active: HWND) {
    if IsIconic(h).as_bool() {
        let _ = ShowWindow(h, SW_RESTORE);
        let _ = SetForegroundWindow(h);
    } else if h == active {
        let _ = ShowWindow(h, SW_MINIMIZE);
    } else {
        let _ = SetForegroundWindow(h);
    }
}

// ---------------------------------------------------------------- docking

unsafe fn dock(hwnd: HWND, register: bool) {
    let (edge, thick) = STATE.with(|s| {
        let s = s.borrow();
        (s.cfg.taskbar.position, cell_size(&s))
    });
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let mut abd = APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uCallbackMessage: WM_APPBAR,
        ..Default::default()
    };
    if register {
        SHAppBarMessage(ABM_NEW, &mut abd);
    }
    abd.uEdge = match edge {
        Edge::Left => ABE_LEFT,
        Edge::Top => ABE_TOP,
        Edge::Right => ABE_RIGHT,
        Edge::Bottom => ABE_BOTTOM,
    };
    abd.rc = RECT { left: 0, top: 0, right: sw, bottom: sh };
    SHAppBarMessage(ABM_QUERYPOS, &mut abd);
    match edge {
        Edge::Left => abd.rc.right = abd.rc.left + thick,
        Edge::Right => abd.rc.left = abd.rc.right - thick,
        Edge::Top => abd.rc.bottom = abd.rc.top + thick,
        Edge::Bottom => abd.rc.top = abd.rc.bottom - thick,
    }
    SHAppBarMessage(ABM_SETPOS, &mut abd);
    let r = abd.rc;
    let _ = MoveWindow(hwnd, r.left, r.top, r.right - r.left, r.bottom - r.top, true);
}

// ---------------------------------------------------------------- painting

unsafe fn fill(hdc: HDC, r: &RECT, c: COLORREF) {
    let b = CreateSolidBrush(c);
    FillRect(hdc, r, b);
    let _ = DeleteObject(b.into());
}

unsafe fn text(hdc: HDC, s: &str, r: &mut RECT, flags: DRAW_TEXT_FORMAT) {
    let mut t: Vec<u16> = s.encode_utf16().collect();
    DrawTextW(hdc, &mut t, r, flags | DT_NOPREFIX);
}

unsafe fn draw_icon(hdc: HDC, icon: HICON, r: &RECT, px: i32, left_pad: Option<i32>) {
    if icon.is_invalid() {
        return;
    }
    let x = match left_pad {
        Some(p) => r.left + p,
        None => r.left + (r.right - r.left - px) / 2,
    };
    let y = r.top + (r.bottom - r.top - px) / 2;
    if !logo::draw_hicon(hdc, icon, x, y, px) {
        let _ = DrawIconEx(hdc, x, y, icon, px, px, 0, None, DI_NORMAL);
    }
}

unsafe fn round_fill(hdc: HDC, r: &RECT, c: COLORREF, radius: i32) {
    logo::fill_round(hdc, r, c.0, None, radius);
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let client = client_rect(hwnd);
    let (cw, ch) = (client.right, client.bottom);

    let mem = CreateCompatibleDC(Some(hdc));
    let bmp = CreateCompatibleBitmap(hdc, cw, ch);
    let old_bmp = SelectObject(mem, bmp.into());

    STATE.with(|s| {
        let s = s.borrow();
        let dark = !matches!(s.cfg.theme.mode, ThemeMode::Light);
        let bg = if dark { COLORREF(0x001C1C1C) } else { COLORREF(0x00F0F0F0) };
        let edge_line = if dark { COLORREF(0x002D2D2D) } else { COLORREF(0x00D5D5D5) };
        let fg = if dark { COLORREF(0x00FFFFFF) } else { COLORREF(0x00000000) };
        let hover_bg = if dark { COLORREF(0x00242424) } else { COLORREF(0x00E3E3E3) };
        let active_bg = if dark { COLORREF(0x00282828) } else { COLORREF(0x00FFFFFF) };
        let face_edge = if dark { COLORREF(0x00363636) } else { COLORREF(0x00D0D0D0) };
        let dim = if dark { COLORREF(0x008E8E8E) } else { COLORREF(0x00707070) };
        let lit = if dark { COLORREF(0x00D0D0D0) } else { COLORREF(0x00303030) };

        fill(mem, &client, bg);
        let old_font = SelectObject(mem, s.font.into());
        SetBkMode(mem, TRANSPARENT);
        SetTextColor(mem, fg);

        let edge = s.cfg.taskbar.position;
        let line = match edge {
            Edge::Bottom => RECT { bottom: 1, ..client },
            Edge::Top => RECT { top: client.bottom - 1, ..client },
            Edge::Left => RECT { left: client.right - 1, ..client },
            Edge::Right => RECT { right: 1, ..client },
        };
        fill(mem, &line, edge_line);

        let px = icon_px(&s);
        let horiz = is_horizontal(edge);
        let radius = sc(&s, (s.cfg.theme.corner_radius as i32).min(8));
        let inset = sc(&s, 4);
        let pill = sc(&s, 3);
        let grp = groups(&s);
        for b in layout(&client, &s) {
            let mut r = b.r;
            // Full bar height is the hit area; the visible face is inset.
            let face = if horiz {
                RECT { top: r.top + inset, bottom: r.bottom - inset, ..r }
            } else {
                RECT { left: r.left + inset, right: r.right - inset, ..r }
            };
            let hovered = s.hover == Some(b.kind);
            let is_active = match b.kind {
                Kind::Win(g) => grp.get(g).is_some_and(|ws| ws.iter().any(|&j| s.wins[j].hwnd == s.active)),
                Kind::Pin(i) => pin_wins(&s, i).iter().any(|&j| s.wins[j].hwnd == s.active),
                _ => false,
            };
            // A selected or hovered group of several windows is drawn as a stack: the
            // front face takes 89% of the width and the full height, and a dimmer
            // card 30% wide and 72% tall peeks out behind it on the right.
            let many = match b.kind {
                Kind::Win(g) => grp.get(g).is_some_and(|ws| ws.len() > 1),
                Kind::Pin(i) => pin_wins(&s, i).len() > 1,
                _ => false,
            };
            let mut front = face;
            let stacked = many && horiz && (is_active || hovered);
            if stacked {
                let (fw, fh) = (face.right - face.left, face.bottom - face.top);
                front.right = face.left + fw * 89 / 100;
                let back = RECT {
                    left: face.right - fw * 30 / 100,
                    right: face.right,
                    top: face.top + fh * 14 / 100,
                    bottom: face.bottom - fh * 14 / 100,
                };
                let (back_fill, back_edge) = if dark { (0x00242424, 0x00363636) } else { (0x00E6E6E6, 0x00C8C8C8) };
                logo::fill_round(mem, &back, back_fill, Some(back_edge), radius);
                // A 1 px gap in the bar colour splits the two cards.
                let gap = RECT { left: front.right, right: front.right + sc(&s, 1).max(1), top: back.top - 1, bottom: back.bottom + 1 };
                fill(mem, &gap, bg);
                // Keep the icon centred on the front face.
                r.right -= face.right - front.right;
            }
            // Faces carry a faint lighter border, like the default taskbar.
            if is_active {
                logo::fill_round(mem, &front, active_bg.0, Some(face_edge.0), radius);
            } else if hovered {
                logo::fill_round(mem, &front, hover_bg.0, Some(face_edge.0), radius);
            }
            // Running indicator: short dim pill, long accent pill when active.
            let rr = r;
            let indicator = |running: bool, active: bool| {
                if !running {
                    return;
                }
                let len = if active { sc(&s, 16) } else { sc(&s, 6) };
                let (cx, cy) = ((rr.left + rr.right) / 2, (rr.top + rr.bottom) / 2);
                let ir = if horiz {
                    RECT { left: cx - len / 2, top: rr.bottom - pill - sc(&s, 4), right: cx + len / 2, bottom: rr.bottom - sc(&s, 4) }
                } else {
                    RECT { left: rr.left + sc(&s, 2), top: cy - len / 2, right: rr.left + sc(&s, 2) + pill, bottom: cy + len / 2 }
                };
                round_fill(mem, &ir, if active { lit } else { dim }, pill / 2);
            };
            match b.kind {
                Kind::Start => {
                    if let Some(l) = &s.start_logo {
                        logo::draw(mem, l, (face.left + face.right - l.px) / 2, (face.top + face.bottom - l.px) / 2);
                    }
                }
                Kind::Pin(i) => {
                    let p = &s.pins[i];
                    if let Some(img) = &p.img {
                        logo::draw(mem, img, r.left + (r.right - r.left - img.px) / 2, r.top + (r.bottom - r.top - img.px) / 2);
                    } else if p.icon.is_invalid() {
                        text(mem, &p.label, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                    } else {
                        draw_icon(mem, p.icon, &r, px, None);
                    }
                    indicator(!pin_wins(&s, i).is_empty(), is_active);
                }
                Kind::Win(g) => {
                    let first = &s.wins[grp[g][0]];
                    match &first.img {
                        Some(img) => logo::draw(mem, img, r.left + (r.right - r.left - img.px) / 2, r.top + (r.bottom - r.top - img.px) / 2),
                        None => draw_icon(mem, first.icon, &r, px, None),
                    }
                    indicator(true, is_active);
                }
                Kind::Clock => {
                    let t = GetLocalTime();
                    let s1 = format!("{:02}:{:02}\n{:02}.{:02}.{}", t.wHour, t.wMinute, t.wDay, t.wMonth, t.wYear);
                    let mut tr = RECT { right: r.right - sc(&s, 10), ..r };
                    text(mem, &s1, &mut tr, DT_RIGHT | DT_VCENTER);
                }
            }
        }
        SelectObject(mem, old_font);
    });

    let _ = BitBlt(hdc, 0, 0, cw, ch, Some(mem), 0, 0, SRCCOPY);
    SelectObject(mem, old_bmp);
    let _ = DeleteObject(bmp.into());
    let _ = DeleteDC(mem);
    let _ = EndPaint(hwnd, &ps);
}

// ---------------------------------------------------------------- input

fn point(lparam: LPARAM) -> POINT {
    POINT { x: (lparam.0 & 0xFFFF) as i16 as i32, y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32 }
}

unsafe fn hit(hwnd: HWND, lparam: LPARAM) -> Option<Kind> {
    let p = point(lparam);
    let c = client_rect(hwnd);
    STATE.with(|s| {
        layout(&c, &s.borrow())
            .into_iter()
            .find(|b| p.x >= b.r.left && p.x < b.r.right && p.y >= b.r.top && p.y < b.r.bottom)
            .map(|b| b.kind)
    })
}

unsafe fn open_start() {
    let key = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_LWIN, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    };
    SendInput(&[key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)], std::mem::size_of::<INPUT>() as i32);
}

unsafe fn left_click(hwnd: HWND, kind: Kind) {
    match kind {
        Kind::Start => {
            if GetKeyState(VK_SHIFT.0 as i32) < 0 {
                open_start();
            } else if let Some(r) = button_screen_rect(hwnd, Kind::Start) {
                start::show(hwnd, r);
            }
        }
        Kind::Win(g) => {
            let (wins, active) = STATE.with(|s| {
                let s = s.borrow();
                let ws: Vec<HWND> = groups(&s).get(g).map(|ws| ws.iter().map(|&j| s.wins[j].hwnd).collect()).unwrap_or_default();
                (ws, s.active)
            });
            click_windows(hwnd, kind, wins, active);
        }
        Kind::Pin(i) => {
            let (target, wins, active) = STATE.with(|s| {
                let s = s.borrow();
                let ws: Vec<HWND> = pin_wins(&s, i).iter().map(|&j| s.wins[j].hwnd).collect();
                (s.pins[i].target.clone(), ws, s.active)
            });
            if target.is_none() {
                let c = client_rect(hwnd);
                let r = STATE.with(|s| layout(&c, &s.borrow()).into_iter().find(|b| b.kind == Kind::Pin(i)).map(|b| b.r));
                if let Some(r) = r {
                    let mut tl = POINT { x: r.left, y: r.top };
                    let mut br = POINT { x: r.right, y: r.bottom };
                    let _ = ClientToScreen(hwnd, &mut tl);
                    let _ = ClientToScreen(hwnd, &mut br);
                    show_popup(hwnd, i, vec![], RECT { left: tl.x, top: tl.y, right: br.x, bottom: br.y });
                }
                return;
            }
            if wins.is_empty() {
                if let Some(t) = target {
                    let t = wide(&t);
                    ShellExecuteW(Some(hwnd), w!("open"), PCWSTR(t.as_ptr()), None, None, SW_SHOWNORMAL);
                }
            } else {
                click_windows(hwnd, kind, wins, active);
            }
        }
        Kind::Clock => {}
    }
}

/// One window: restore, focus or minimize it. Several: list them in a flyout.
unsafe fn click_windows(bar: HWND, kind: Kind, wins: Vec<HWND>, active: HWND) {
    match wins.len() {
        0 => {}
        1 => toggle(wins[0], active),
        _ => {
            if let Some(r) = button_screen_rect(bar, kind) {
                show_popup(bar, 0, wins, r);
            }
        }
    }
}

// ---------------------------------------------------------------- pin editing

const PINNED_GRID: &str = "Pinned";

/// The grid that holds pins made from the bar. Created on first use.
fn pinned_grid(cfg: &mut Config) -> &mut Grid {
    let at = cfg.grids.iter().position(|g| g.name == PINNED_GRID && g.placement == Placement::InTaskbar);
    let at = at.unwrap_or_else(|| {
        cfg.grids.push(Grid { name: PINNED_GRID.into(), placement: Placement::InTaskbar, columns: 1, rows: 1, slots: vec![] });
        cfg.grids.len() - 1
    });
    &mut cfg.grids[at]
}

/// Write `config.json` atomically; the config watcher then reloads the bar.
fn save_config(cfg: &Config) {
    let dir = config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("config.json");
    if let Ok(json) = cfg.to_json() {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// Apply `edit` to a copy of the current config and save it.
fn edit_pins(edit: impl FnOnce(&mut Grid)) {
    let mut cfg = STATE.with(|s| s.borrow().cfg.clone());
    let g = pinned_grid(&mut cfg);
    edit(g);
    g.columns = g.slots.len().clamp(1, 255) as u8;
    g.rows = 1;
    save_config(&cfg);
}

/// Move local pin `from` to where local pin `to` is. False if either is not local.
fn reorder_pin(from: usize, to: usize) -> bool {
    let (a, b) = STATE.with(|s| {
        let s = s.borrow();
        (s.pins.get(from).and_then(|p| p.local), s.pins.get(to).and_then(|p| p.local))
    });
    let (Some(a), Some(b)) = (a, b) else { return false };
    edit_pins(|g| {
        if a < g.slots.len() && b < g.slots.len() {
            let slot = g.slots.remove(a);
            g.slots.insert(b, slot);
        }
    });
    true
}

fn pin_local(from: &Win) {
    let path = match &from.aumid {
        Some(a) => format!("{}{a}", winpins::APPS_FOLDER),
        None => from.path.clone(),
    };
    if path.is_empty() {
        return;
    }
    edit_pins(|g| g.slots.push(Slot::App { path, label: None }));
}

const CMD_CLOSE: usize = 1;
const CMD_SETTINGS: usize = 2;
const CMD_EXIT: usize = 3;
const CMD_PIN: usize = 4;
const CMD_UNPIN: usize = 5;
const CMD_LEFT: usize = 6;
const CMD_RIGHT: usize = 7;

unsafe fn context_menu(hwnd: HWND, target: Option<Kind>) {
    let Ok(menu) = CreatePopupMenu() else { return };
    // What this button can do depends on what it is.
    let wins = button_windows(target);
    let (pin_local_idx, synced, can_pin) = STATE.with(|s| {
        let s = s.borrow();
        match target {
            Some(Kind::Win(g)) => {
                let first = groups(&s).get(g).and_then(|ws| ws.first().copied()).map(|j| &s.wins[j]);
                (None, false, first.is_some_and(|w| (w.aumid.is_some() || !w.path.is_empty()) && !pinned_exe(&s, w)))
            }
            Some(Kind::Pin(i)) => (s.pins[i].local.map(|l| (i, l, s.pins.iter().filter_map(|p| p.local).max())), s.pins[i].synced, false),
            _ => (None, false, false),
        }
    });
    if !wins.is_empty() {
        let label = if wins.len() > 1 { w!("Close all windows") } else { w!("Close window") };
        let _ = AppendMenuW(menu, MF_STRING, CMD_CLOSE, label);
    }
    if can_pin {
        let _ = AppendMenuW(menu, MF_STRING, CMD_PIN, w!("Pin to taskbar"));
    }
    if let Some((_, local, max)) = pin_local_idx {
        let _ = AppendMenuW(menu, MF_STRING, CMD_UNPIN, w!("Unpin from taskbar"));
        let left = if local > 0 { MF_STRING } else { MF_GRAYED };
        let right = if Some(local) < max { MF_STRING } else { MF_GRAYED };
        let _ = AppendMenuW(menu, left, CMD_LEFT, w!("Move left"));
        let _ = AppendMenuW(menu, right, CMD_RIGHT, w!("Move right"));
    }
    if synced {
        let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, w!("Pinned in the Windows taskbar"));
    }
    if !wins.is_empty() || pin_local_idx.is_some() || synced {
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    }
    let _ = AppendMenuW(menu, MF_STRING, CMD_SETTINGS, w!("tessera settings"));
    let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, w!("Exit tessera"));
    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let bottom = STATE.with(|s| matches!(s.borrow().cfg.taskbar.position, Edge::Bottom));
    let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON | if bottom { TPM_BOTTOMALIGN } else { TRACK_POPUP_MENU_FLAGS(0) };
    let _ = SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenuEx(menu, flags.0, pt.x, pt.y, hwnd, None).0 as usize;
    let _ = DestroyMenu(menu);
    match cmd {
        CMD_CLOSE => {
            for h in &wins {
                let _ = PostMessageW(Some(*h), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        CMD_PIN => {
            if let Some(Kind::Win(g)) = target {
                let w = STATE.with(|s| {
                    let s = s.borrow();
                    groups(&s).get(g).and_then(|ws| ws.first()).map(|&j| (s.wins[j].aumid.clone(), s.wins[j].path.clone()))
                });
                if let Some((aumid, path)) = w {
                    pin_local(&Win { hwnd: HWND::default(), title: String::new(), exe: String::new(), icon: HICON::default(), img: None, aumid, path });
                }
            }
        }
        CMD_UNPIN | CMD_LEFT | CMD_RIGHT => {
            if let Some((_, local, _)) = pin_local_idx {
                edit_pins(|g| match cmd {
                    CMD_UNPIN if local < g.slots.len() => {
                        g.slots.remove(local);
                    }
                    CMD_LEFT if local > 0 && local < g.slots.len() => g.slots.swap(local, local - 1),
                    CMD_RIGHT if local + 1 < g.slots.len() => g.slots.swap(local, local + 1),
                    _ => {}
                });
            }
        }
        CMD_SETTINGS => {
            if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("tessera-config.exe"))) {
                let d = wide(&dir.to_string_lossy());
                ShellExecuteW(Some(hwnd), w!("open"), PCWSTR(d.as_ptr()), None, None, SW_SHOWNORMAL);
            }
        }
        CMD_EXIT => {
            let _ = DestroyWindow(hwnd);
        }
        _ => {}
    }
}

/// The windows behind a button: a group's, or a pin's running ones.
fn button_windows(kind: Option<Kind>) -> Vec<HWND> {
    STATE.with(|s| {
        let s = s.borrow();
        match kind {
            Some(Kind::Win(g)) => groups(&s).get(g).map(|ws| ws.iter().map(|&j| s.wins[j].hwnd).collect()).unwrap_or_default(),
            Some(Kind::Pin(i)) => pin_wins(&s, i).iter().map(|&j| s.wins[j].hwnd).collect(),
            _ => vec![],
        }
    })
}

fn win_at(kind: Option<Kind>) -> Option<HWND> {
    match kind {
        Some(Kind::Win(_)) => button_windows(kind).first().copied(),
        _ => None,
    }
}

unsafe fn arm_clock(hwnd: HWND) {
    let t = GetLocalTime();
    let ms = 60_000 - (t.wSecond as u32 * 1000 + t.wMilliseconds as u32) + 50;
    SetTimer(Some(hwnd), CLOCK_TIMER, ms, None);
}

// ---------------------------------------------------------------- group popup

const POPUP_CLASS: PCWSTR = w!("TesseraPopup");

fn popup_row(s: &State) -> i32 {
    sc(s, 36)
}

/// Rows in the open popup: a group's items, or the listed windows.
fn popup_len(s: &State, pin: usize) -> usize {
    if s.popup_wins.is_empty() {
        s.pins.get(pin).map_or(0, |p| p.items.len())
    } else {
        s.popup_wins.len()
    }
}

/// Open the popup for group pin `pin`, or for `wins` when that is non-empty,
/// anchored to the button's screen rect.
unsafe fn show_popup(bar: HWND, pin: usize, wins: Vec<HWND>, button: RECT) {
    let (w, h, edge) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.popup_wins = wins;
        let n = popup_len(&s, pin).max(1) as i32;
        let width = if s.popup_wins.is_empty() { 240 } else { 300 };
        (sc(&s, width), n * popup_row(&s) + sc(&s, 8), s.cfg.taskbar.position)
    });
    let (x, y) = match edge {
        Edge::Bottom => (button.left, button.top - h),
        Edge::Top => (button.left, button.bottom),
        Edge::Left => (button.right, button.top),
        Edge::Right => (button.left - w, button.top),
    };
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let (x, y) = (x.clamp(0, (sw - w).max(0)), y.clamp(0, (sh - h).max(0)));
    STATE.with(|s| s.borrow_mut().popup = Some((pin, None)));
    let Ok(hinst) = GetModuleHandleW(None) else { return };
    let Ok(p) = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        POPUP_CLASS,
        w!(""),
        WS_POPUP | WS_VISIBLE | WS_BORDER,
        x, y, w, h,
        Some(bar), None, Some(hinst.into()), None,
    ) else {
        return;
    };
    let _ = SetForegroundWindow(p);
}

unsafe fn paint_popup(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let c = client_rect(hwnd);
    STATE.with(|s| {
        let s = s.borrow();
        let Some((pin, hover)) = s.popup else { return };
        let dark = !matches!(s.cfg.theme.mode, ThemeMode::Light);
        let bg = if dark { COLORREF(0x00202020) } else { COLORREF(0x00F3F3F3) };
        let fg = if dark { COLORREF(0x00FFFFFF) } else { COLORREF(0x00000000) };
        let hov = if dark { COLORREF(0x00404040) } else { COLORREF(0x00D0D0D0) };
        fill(hdc, &c, bg);
        let old = SelectObject(hdc, s.font.into());
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, fg);
        let row = popup_row(&s);
        let px = icon_px(&s);
        let pad = sc(&s, 4);
        let text_x = sc(&s, 10) + px + sc(&s, 10);
        if popup_len(&s, pin) == 0 {
            let mut r = c;
            text(hdc, "Empty group. Add items in tessera settings.", &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
        let row_rect = |i: usize| RECT { left: pad, top: pad + i as i32 * row, right: c.right - pad, bottom: pad + (i as i32 + 1) * row };
        if s.popup_wins.is_empty() {
            for (i, it) in s.pins[pin].items.iter().enumerate() {
                let r = row_rect(i);
                if hover == Some(i) {
                    fill(hdc, &r, hov);
                }
                draw_icon(hdc, it.icon, &r, px, Some(sc(&s, 10)));
                let mut tr = RECT { left: r.left + text_x, top: r.top, right: r.right - sc(&s, 8), bottom: r.bottom };
                text(hdc, &it.label, &mut tr, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            }
        } else {
            for (i, h) in s.popup_wins.iter().enumerate() {
                let Some(w) = s.wins.iter().find(|w| w.hwnd == *h) else { continue };
                let r = row_rect(i);
                if hover == Some(i) {
                    fill(hdc, &r, hov);
                }
                match &w.img {
                    Some(img) => logo::draw(hdc, img, r.left + sc(&s, 10), r.top + (r.bottom - r.top - img.px) / 2),
                    None => draw_icon(hdc, w.icon, &r, px, Some(sc(&s, 10))),
                }
                let mut tr = RECT { left: r.left + text_x, top: r.top, right: r.right - sc(&s, 8), bottom: r.bottom };
                text(hdc, &w.title, &mut tr, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            }
        }
        SelectObject(hdc, old);
    });
    let _ = EndPaint(hwnd, &ps);
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint_popup(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let p = point(lparam);
            let row = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let r = popup_row(&s);
                let pad = sc(&s, 4);
                let Some((pin, old)) = s.popup else { return false };
                let i = ((p.y - pad) / r) as usize;
                let new = (p.y >= pad && i < popup_len(&s, pin)).then_some(i);
                s.popup = Some((pin, new));
                old != new
            });
            if row {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            // A window row focuses that window; a group row launches its item.
            let (win, target) = STATE.with(|s| {
                let s = s.borrow();
                let Some((pin, Some(i))) = s.popup else { return (None, None) };
                if s.popup_wins.is_empty() {
                    (None, s.pins.get(pin).and_then(|p| p.items.get(i)).and_then(|it| it.target.clone()))
                } else {
                    (s.popup_wins.get(i).copied(), None)
                }
            });
            let _ = DestroyWindow(hwnd);
            if let Some(h) = win {
                toggle(h, HWND::default());
            }
            if let Some(t) = target {
                let t = wide(&t);
                ShellExecuteW(None, w!("open"), PCWSTR(t.as_ptr()), None, None, SW_SHOWNORMAL);
            }
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        // Losing focus (click elsewhere) dismisses the popup.
        WM_ACTIVATE if (wparam.0 & 0xFFFF) == 0 => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.popup = None;
                s.popup_wins.clear();
            });
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == SHELLHOOK.load(Ordering::Relaxed) && msg != 0 {
        match wparam.0 {
            HSHELL_WINDOWCREATED | HSHELL_WINDOWDESTROYED => rescan(hwnd),
            HSHELL_WINDOWACTIVATED | HSHELL_RUDEAPPACTIVATED => {
                STATE.with(|s| s.borrow_mut().active = HWND(lparam.0 as *mut c_void));
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            HSHELL_REDRAW => {
                let h = HWND(lparam.0 as *mut c_void);
                let known = STATE.with(|s| s.borrow().wins.iter().any(|w| w.hwnd == h));
                if known {
                    refresh_window(hwnd, h);
                } else {
                    rescan(hwnd);
                }
            }
            _ => {}
        }
        return LRESULT(0);
    }
    match msg {
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_TIMER if wparam.0 == CLOCK_TIMER => {
            arm_clock(hwnd);
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let h = hit(hwnd, lparam);
            let changed = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let c = s.hover != h;
                s.hover = h;
                c
            });
            if changed {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            STATE.with(|s| s.borrow_mut().hover = None);
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            // Pressing one of tessera's own pins may start a drag to reorder it.
            if let Some(Kind::Pin(i)) = hit(hwnd, lparam) {
                if STATE.with(|s| s.borrow().pins[i].local.is_some()) {
                    STATE.with(|s| s.borrow_mut().drag = Some(i));
                    SetCapture(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let dragging = STATE.with(|s| s.borrow_mut().drag.take());
            if dragging.is_some() {
                let _ = ReleaseCapture();
            }
            let up = hit(hwnd, lparam);
            if let (Some(from), Some(Kind::Pin(to))) = (dragging, up) {
                if from != to && reorder_pin(from, to) {
                    return LRESULT(0);
                }
            }
            if let Some(k) = up {
                left_click(hwnd, k);
            }
            LRESULT(0)
        }
        WM_MBUTTONUP => {
            if let Some(h) = win_at(hit(hwnd, lparam)) {
                let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            context_menu(hwnd, hit(hwnd, lparam));
            LRESULT(0)
        }
        WM_APPBAR if wparam.0 as u32 == ABN_POSCHANGED => {
            dock(hwnd, false);
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            dock(hwnd, false);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = DeregisterShellHookWindow(hwnd);
            let _ = KillTimer(Some(hwnd), CLOCK_TIMER);
            let mut abd = APPBARDATA {
                cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                hWnd: hwnd,
                ..Default::default()
            };
            SHAppBarMessage(ABM_REMOVE, &mut abd);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn apply_config(hwnd: HWND, cfg: Config) {
    logo::clear_cache();
    let pins = build_pins(&cfg);
    let tiles = build_start_tiles(&cfg);
    let (mut old, mut old_tiles) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let old = std::mem::replace(&mut s.pins, pins);
        let old_tiles = std::mem::replace(&mut s.start_tiles, tiles);
        s.cfg = cfg;
        s.hover = None;
        (old, old_tiles)
    });
    free_pins(&mut old);
    free_pins(&mut old_tiles);
    dock(hwnd, false);
    let _ = InvalidateRect(Some(hwnd), None, true);
}

fn main() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED).ok();
        let hinst = GetModuleHandleW(None)?;
        let class = w!("TesseraBar");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let pc = WNDCLASSW {
            lpfnWndProc: Some(popup_proc),
            hInstance: hinst.into(),
            lpszClassName: POPUP_CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&pc);
        start::register(hinst.into())?;
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class,
            w!("tessera"),
            WS_POPUP | WS_VISIBLE,
            0, 0, 100, 48,
            None, None, Some(hinst.into()), None,
        )?;

        let dpi = GetDpiForWindow(hwnd);
        let font = CreateFontW(
            -(9 * dpi as i32 / 72), 0, 0, 0, 400, 0, 0, 0,
            DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0,
            w!("Segoe UI"),
        );
        logo::startup();
        let start_logo = logo::render(22 * dpi as i32 / 96);
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.dpi = dpi.max(96);
            s.font = font;
            s.start_logo = start_logo;
            s.active = GetForegroundWindow();
        });
        apply_config(hwnd, load_config());
        dock(hwnd, true);

        SHELLHOOK.store(RegisterWindowMessageW(w!("SHELLHOOK")), Ordering::Relaxed);
        let _ = RegisterShellHookWindow(hwnd);
        rescan(hwnd);
        arm_clock(hwnd);

        // Wake on config changes without a thread or a timer.
        let dir = config_dir();
        let _ = std::fs::create_dir_all(&dir);
        let dir_w = wide(&dir.to_string_lossy());
        let watch = FindFirstChangeNotificationW(
            PCWSTR(dir_w.as_ptr()),
            false,
            FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME,
        )
        .ok();
        // Also wake when the Windows taskbar pins change, so synced pins follow.
        let win_pins = winpins::Watch::new();
        let mut handles: Vec<HANDLE> = watch.iter().copied().collect();
        if let Some(w) = &win_pins {
            handles.extend(w.handles());
        }

        let mut msg = MSG::default();
        'outer: loop {
            let r = MsgWaitForMultipleObjects(Some(&handles), false, INFINITE, QS_ALLINPUT);
            let idx = r.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
            if idx < handles.len() {
                let h = handles[idx];
                if Some(h) == watch {
                    let _ = FindNextChangeNotification(h);
                } else if let Some(w) = &win_pins {
                    w.rearm(h);
                }
                apply_config(hwnd, load_config());
                continue;
            }
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    break 'outer;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if let Some(h) = watch {
            let _ = FindCloseChangeNotification(h);
        }
        let mut pins = STATE.with(|s| std::mem::take(&mut s.borrow_mut().pins));
        free_pins(&mut pins);
        let mut tiles = STATE.with(|s| std::mem::take(&mut s.borrow_mut().start_tiles));
        free_pins(&mut tiles);
        let _ = DeleteObject(font.into());
        drop(STATE.with(|s| s.borrow_mut().start_logo.take()));
        logo::clear_cache();
        logo::shutdown();
    }
    Ok(())
}

/// Slots of every Start menu grid, with groups expanded into their items.
unsafe fn build_start_tiles(cfg: &Config) -> Vec<Pin> {
    let mut out = vec![];
    for p in cfg
        .grids
        .iter()
        .filter(|g| g.placement == Placement::StartMenu)
        .flat_map(|g| g.slots.iter())
        .filter_map(|s| pin_from(s))
    {
        if p.target.is_none() {
            let mut p = p;
            if !p.icon.is_invalid() {
                let _ = DestroyIcon(p.icon);
            }
            out.append(&mut p.items);
        } else {
            out.push(p);
        }
    }
    out
}

/// Screen-space rectangle of a bar button, for anchoring popups.
unsafe fn button_screen_rect(hwnd: HWND, kind: Kind) -> Option<RECT> {
    let c = client_rect(hwnd);
    let r = STATE.with(|s| layout(&c, &s.borrow()).into_iter().find(|b| b.kind == kind).map(|b| b.r))?;
    let mut tl = POINT { x: r.left, y: r.top };
    let mut br = POINT { x: r.right, y: r.bottom };
    let _ = ClientToScreen(hwnd, &mut tl);
    let _ = ClientToScreen(hwnd, &mut br);
    Some(RECT { left: tl.x, top: tl.y, right: br.x, bottom: br.y })
}
