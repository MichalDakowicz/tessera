//! tessera shell: docks an app bar and draws the user's taskbar grids.
//!
//! Efficiency rules (see PERF.md): no polling, no background threads, no
//! resources held between paints. The loop blocks in the kernel until a window
//! message or a config-file change arrives.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::path::PathBuf;

use tessera_core::{Config, Edge, Placement, Slot, ThemeMode};
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_APPBAR: u32 = WM_APP + 1;
const WM_MOUSELEAVE: u32 = 0x02A3;

struct State {
    cfg: Config,
    /// Flattened visible slots of all in-taskbar grids, in order.
    items: Vec<Item>,
    hover: Option<usize>,
}

struct Item {
    label: String,
    target: Option<String>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State { cfg: Config::default(), items: vec![], hover: None });
}

fn config_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("tessera")
}

fn load_config() -> Config {
    std::fs::read_to_string(config_dir().join("config.json"))
        .ok()
        .and_then(|s| Config::from_json(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

fn flatten(cfg: &Config) -> Vec<Item> {
    let mut out = vec![];
    for g in cfg.grids.iter().filter(|g| g.placement == Placement::InTaskbar) {
        for s in &g.slots {
            match s {
                Slot::Empty => {}
                Slot::App { path, label } | Slot::Folder { path, label } => out.push(Item {
                    label: label.clone().unwrap_or_else(|| {
                        std::path::Path::new(path)
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.clone())
                    }),
                    target: Some(path.clone()),
                }),
                // Group popups come with the grid popup work.
                Slot::Group { label, .. } => out.push(Item { label: label.clone(), target: None }),
            }
        }
    }
    out
}

fn is_horizontal(e: Edge) -> bool {
    matches!(e, Edge::Top | Edge::Bottom)
}

fn cell_size(cfg: &Config) -> i32 {
    cfg.taskbar.icon_size as i32 + 24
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

fn is_dark(cfg: &Config) -> bool {
    !matches!(cfg.theme.mode, ThemeMode::Light)
}

/// Register or re-position the app bar so other windows keep clear of it.
unsafe fn dock(hwnd: HWND, register: bool) {
    let (cfg_edge, thick, item_count) = STATE.with(|s| {
        let s = s.borrow();
        (s.cfg.taskbar.position, cell_size(&s.cfg), s.items.len() as i32)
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
    abd.uEdge = match cfg_edge {
        Edge::Left => ABE_LEFT,
        Edge::Top => ABE_TOP,
        Edge::Right => ABE_RIGHT,
        Edge::Bottom => ABE_BOTTOM,
    };
    abd.rc = RECT { left: 0, top: 0, right: sw, bottom: sh };
    SHAppBarMessage(ABM_QUERYPOS, &mut abd);
    match cfg_edge {
        Edge::Left => abd.rc.right = abd.rc.left + thick,
        Edge::Right => abd.rc.left = abd.rc.right - thick,
        Edge::Top => abd.rc.bottom = abd.rc.top + thick,
        Edge::Bottom => abd.rc.top = abd.rc.bottom - thick,
    }
    // Shrink the bar along its length to fit its items (min one cell).
    let len = (item_count.max(1)) * thick;
    if is_horizontal(cfg_edge) {
        abd.rc.right = abd.rc.left + len.min(sw);
    } else {
        abd.rc.bottom = abd.rc.top + len.min(sh);
    }
    SHAppBarMessage(ABM_SETPOS, &mut abd);
    let r = abd.rc;
    let _ = MoveWindow(hwnd, r.left, r.top, r.right - r.left, r.bottom - r.top, true);
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut client = RECT::default();
    let _ = GetClientRect(hwnd, &mut client);

    STATE.with(|s| {
        let s = s.borrow();
        let dark = is_dark(&s.cfg);
        let bg = if dark { COLORREF(0x00202020) } else { COLORREF(0x00F3F3F3) };
        let fg = if dark { COLORREF(0x00FFFFFF) } else { COLORREF(0x00000000) };
        let accent = colorref(&s.cfg.theme.accent, 0x00D3D322);

        let brush = CreateSolidBrush(bg);
        FillRect(hdc, &client, brush);
        let _ = DeleteObject(brush.into());

        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, fg);
        let cell = cell_size(&s.cfg);
        let horiz = is_horizontal(s.cfg.taskbar.position);
        for (i, it) in s.items.iter().enumerate() {
            let i32i = i as i32;
            let mut r = if horiz {
                RECT { left: i32i * cell, top: 0, right: (i32i + 1) * cell, bottom: client.bottom }
            } else {
                RECT { left: 0, top: i32i * cell, right: client.right, bottom: (i32i + 1) * cell }
            };
            if s.hover == Some(i) {
                let hb = CreateSolidBrush(accent);
                let mut inner = r;
                let _ = InflateRect(&mut inner, -3, -3);
                FrameRect(hdc, &inner, hb);
                let _ = DeleteObject(hb.into());
            }
            let mut text = wide(&it.label);
            text.pop();
            DrawTextW(hdc, &mut text, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
    });
    let _ = EndPaint(hwnd, &ps);
}

fn hit(lparam: LPARAM) -> Option<usize> {
    let x = (lparam.0 & 0xFFFF) as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
    STATE.with(|s| {
        let s = s.borrow();
        let cell = cell_size(&s.cfg);
        let pos = if is_horizontal(s.cfg.taskbar.position) { x } else { y };
        let i = (pos / cell) as usize;
        (pos >= 0 && i < s.items.len()).then_some(i)
    })
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let h = hit(lparam);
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
        WM_LBUTTONUP => {
            let target = hit(lparam).and_then(|i| STATE.with(|s| s.borrow().items[i].target.clone()));
            if let Some(t) = target {
                let t = wide(&t);
                ShellExecuteW(None, w!("open"), PCWSTR(t.as_ptr()), None, None, SW_SHOWNORMAL);
            }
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

fn reload(hwnd: HWND) {
    let cfg = load_config();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.items = flatten(&cfg);
        s.cfg = cfg;
        s.hover = None;
    });
    unsafe {
        dock(hwnd, false);
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
}

fn main() -> Result<()> {
    unsafe {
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
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class,
            w!("tessera"),
            WS_POPUP | WS_VISIBLE,
            0, 0, 100, 48,
            None, None, Some(hinst.into()), None,
        )?;

        let cfg = load_config();
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.items = flatten(&cfg);
            s.cfg = cfg;
        });
        dock(hwnd, true);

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
        let handles: Vec<HANDLE> = watch.iter().copied().collect();

        let mut msg = MSG::default();
        'outer: loop {
            let r = MsgWaitForMultipleObjects(Some(&handles), false, INFINITE, QS_ALLINPUT);
            if r == WAIT_OBJECT_0 && !handles.is_empty() {
                if let Some(h) = watch {
                    let _ = FindNextChangeNotification(h);
                }
                reload(hwnd);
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
    }
    Ok(())
}
