//! Start menu: a popup with a search box, a pinned tile grid, and ranked
//! results over installed apps plus user-chosen folders.
//!
//! Memory rule: everything here (window, index, icon cache) is created when the
//! menu opens and dropped when it closes. Folder scanning runs on one
//! short-lived thread and posts its result back.

use std::collections::HashMap;
use std::path::Path;

use super::*;
use tessera_core::SearchSort;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};

#[path = "start_paint.rs"]
mod start_paint;
#[path = "start_search.rs"]
mod start_search;

use start_search::{scan_apps, scan_files, search, Entry};

const START_CLASS: PCWSTR = w!("TesseraStart");
const WM_START_FILES: u32 = WM_APP + 2;
const WM_START_KEY: u32 = WM_APP + 3;
const WM_CTLCOLOREDIT: u32 = 0x0133;
const EN_CHANGE: usize = 0x0300;
pub(crate) const SEARCH_HINT: &str = "Search apps, files and folders";

struct Start {
    win: HWND,
    edit: HWND,
    index: Vec<Entry>,
    results: Vec<usize>,
    sel: usize,
    hover: Option<usize>,
    icons: HashMap<String, HICON>,
    brush: HBRUSH,
    sort: SearchSort,
    scanning: bool,
}

thread_local! {
    static START: RefCell<Option<Start>> = const { RefCell::new(None) };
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

// ---------------------------------------------------------------- layout

struct Metrics {
    pad: i32,
    edit_h: i32,
    top: i32,
    row: i32,
    tile_w: i32,
    tile_h: i32,
}

fn metrics(s: &State) -> Metrics {
    let pad = sc(s, 16);
    let edit_h = sc(s, 36);
    Metrics { pad, edit_h, top: pad * 2 + edit_h, row: sc(s, 52), tile_w: sc(s, 104), tile_h: sc(s, 92) }
}

/// The search field: the full `edit_h` box, painted by the parent (fill plus 1 px outline). The
/// edit control sits inside it at its own line height, see `edit_pos`.
fn field_rect(c: &RECT, m: &Metrics) -> RECT {
    RECT { left: m.pad, top: m.pad, right: c.right - m.pad, bottom: m.pad + m.edit_h }
}

/// Where the edit control goes inside `field`: horizontal padding, `line_h` tall, centred.
fn edit_pos(field: &RECT, line_h: i32, pad_x: i32) -> RECT {
    let top = field.top + ((field.bottom - field.top - line_h) / 2).max(0);
    RECT { left: field.left + pad_x, top, right: field.right - pad_x, bottom: top + line_h }
}

/// Line height of `font` in pixels.
unsafe fn line_height(font: HFONT) -> i32 {
    let dc = GetDC(None);
    let old = SelectObject(dc, font.into());
    let mut tm = TEXTMETRICW::default();
    let _ = GetTextMetricsW(dc, &mut tm);
    SelectObject(dc, old);
    ReleaseDC(None, dc);
    tm.tmHeight.max(1)
}

fn max_rows(c: &RECT, m: &Metrics) -> usize {
    (((c.bottom - m.top - m.pad) / m.row).max(1)) as usize
}

fn tile_rect(i: usize, c: &RECT, m: &Metrics) -> RECT {
    let cols = (((c.right - m.pad * 2) / m.tile_w).max(1)) as usize;
    let (col, row) = ((i % cols) as i32, (i / cols) as i32);
    let x = m.pad + col * m.tile_w;
    let y = m.top + row * m.tile_h;
    RECT { left: x, top: y, right: x + m.tile_w, bottom: y + m.tile_h }
}

fn row_rect(i: usize, c: &RECT, m: &Metrics) -> RECT {
    let y = m.top + i as i32 * m.row;
    RECT { left: m.pad / 2, top: y, right: c.right - m.pad / 2, bottom: y + m.row }
}

fn item_rect(i: usize, searching: bool, c: &RECT, m: &Metrics) -> RECT {
    if searching {
        row_rect(i, c, m)
    } else {
        tile_rect(i, c, m)
    }
}

fn item_count(st: &Start, s: &State, searching: bool) -> usize {
    if searching {
        st.results.len()
    } else {
        s.start_tiles.len()
    }
}

/// Drop the icon cache when `extra` more icons would push it past its bound. Done before a frame
/// loads its rows, so an icon already loaded for the frame is never destroyed under it.
unsafe fn trim_icons(st: &mut Start, extra: usize) {
    if st.icons.len() + extra > 96 {
        for (_, h) in st.icons.drain() {
            if !h.is_invalid() {
                let _ = DestroyIcon(h);
            }
        }
        logo::clear_cache();
    }
}

unsafe fn icon_for(st: &mut Start, path: &str) -> HICON {
    trim_icons(st, 0);
    *st.icons.entry(path.to_string()).or_insert_with(|| file_icon(Path::new(path)))
}

fn is_searching(edit: HWND) -> bool {
    unsafe { GetWindowTextLengthW(edit) > 0 }
}

fn edit_text(edit: HWND) -> String {
    unsafe {
        let mut buf = [0u16; 256];
        let n = GetWindowTextW(edit, &mut buf);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
}

// ---------------------------------------------------------------- show

pub unsafe fn show(bar: HWND, button: RECT) {
    if is_open() {
        return;
    }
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
    let Ok(hinst) = GetModuleHandleW(None) else { return };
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
        return;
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
        return;
    };
    SendMessageW(edit, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
    // Always open on an empty box, before the subclass can react to it.
    let _ = SetWindowTextW(edit, w!(""));
    let _ = SetWindowSubclass(edit, Some(edit_proc), 1, win.0 as usize);
    start_edit::init();

    let scanning = !paths.is_empty();
    START.with(|st| {
        *st.borrow_mut() = Some(Start {
            win,
            edit,
            index: scan_apps(),
            results: Vec::new(),
            sel: 0,
            hover: None,
            icons: HashMap::new(),
            brush: CreateSolidBrush(bg),
            sort,
            scanning,
        });
    });
    if scanning {
        let h = win.0 as isize;
        std::thread::spawn(move || {
            let files = Box::into_raw(Box::new(scan_files(paths)));
            let hwnd = HWND(h as *mut c_void);
            if PostMessageW(Some(hwnd), WM_START_FILES, WPARAM(0), LPARAM(files as isize)).is_err() {
                drop(Box::from_raw(files));
            }
        });
    }
    material::apply(win, false);
    let _ = ShowWindow(win, SW_SHOW);
    let _ = SetForegroundWindow(win);
    let _ = SetFocus(Some(edit));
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
        WM_PAINT => {
            // Opaque default: the control paints itself, then the hint goes over an empty box.
            let _ = HideCaret(Some(hwnd));
            let r = DefSubclassProc(hwnd, msg, wparam, lparam);
            start_edit::hint_on_window(hwnd);
            let _ = ShowCaret(Some(hwnd));
            return r;
        }
        WM_KEYDOWN if matches!(wparam.0 as u16, 0x26 | 0x28 | 0x0D | 0x1B) => {
            SendMessageW(parent, WM_START_KEY, Some(wparam), Some(LPARAM(0)));
            return LRESULT(0);
        }
        // Swallow the char for Enter/Esc so the edit does not beep.
        WM_CHAR if matches!(wparam.0, 0x0D | 0x1B) => return LRESULT(0),
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, Some(edit_proc), 1);
        }
        _ => {}
    }
    let r = DefSubclassProc(hwnd, msg, wparam, lparam);
    // The control draws typing, selection, focus and scrolling itself, outside WM_PAINT, which
    // leaves alpha 0 on the alpha path. Repaint through our own paint right away.
    if start_edit::redraws(msg, wparam) && start_edit::wanted() {
        let _ = RedrawWindow(Some(hwnd), None, None, RDW_INVALIDATE | RDW_UPDATENOW);
    }
    r
}

// ---------------------------------------------------------------- actions

unsafe fn recompute(hwnd: HWND) {
    let c = client_rect(hwnd);
    let rows = STATE.with(|s| max_rows(&c, &metrics(&s.borrow())));
    let edit = START.with(|st| {
        st.borrow_mut().as_mut().map(|st| {
            let q = edit_text(st.edit);
            st.results = search(&st.index, &q, st.sort, rows);
            st.sel = 0;
            st.hover = None;
            st.edit
        })
    });
    if let Some(edit) = edit.filter(|_| start_edit::wanted()) {
        let _ = InvalidateRect(Some(edit), None, false);
    }
    let _ = InvalidateRect(Some(hwnd), None, false);
}

unsafe fn open_path(path: &str) {
    let t = wide(path);
    ShellExecuteW(None, w!("open"), PCWSTR(t.as_ptr()), None, None, SW_SHOWNORMAL);
}

/// Launch item `i` of the current view and close the menu.
unsafe fn activate(hwnd: HWND, i: usize) {
    let path = STATE.with(|s| {
        START.with(|st| {
            let st = st.borrow();
            let st = st.as_ref()?;
            if is_searching(st.edit) {
                st.results.get(i).map(|&r| st.index[r].path.clone())
            } else {
                s.borrow().start_tiles.get(i).and_then(|t| t.target.clone())
            }
        })
    });
    if let Some(p) = path {
        open_path(&p);
        let _ = DestroyWindow(hwnd);
    }
}

unsafe fn hit(hwnd: HWND, lparam: LPARAM) -> Option<usize> {
    let p = point(lparam);
    let c = client_rect(hwnd);
    STATE.with(|s| {
        let s = s.borrow();
        let m = metrics(&s);
        START.with(|st| {
            let st = st.borrow();
            let st = st.as_ref()?;
            let searching = is_searching(st.edit);
            let n = if searching { st.results.len().min(max_rows(&c, &m)) } else { item_count(st, &s, false) };
            (0..n).find(|&i| {
                let mut r = item_rect(i, searching, &c, &m);
                if !searching {
                    r.top += sc(&s, 20);
                    r.bottom += sc(&s, 20);
                }
                p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
            })
        })
    })
}

unsafe extern "system" fn start_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            start_paint::paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_COMMAND if (wparam.0 >> 16) == EN_CHANGE => {
            recompute(hwnd);
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let p = STATE.with(|s| s.borrow().pal);
            let hdc = HDC(wparam.0 as *mut c_void);
            SetTextColor(hdc, rgb(p.menu_text));
            SetBkColor(hdc, rgb(field_bg(&p)));
            LRESULT(START.with(|st| st.borrow().as_ref().map_or(0, |s| s.brush.0 as isize)))
        }
        WM_START_KEY => {
            match wparam.0 as u16 {
                0x1B => {
                    let _ = DestroyWindow(hwnd);
                }
                0x0D => {
                    let sel = START.with(|st| st.borrow().as_ref().map_or(0, |s| s.sel));
                    activate(hwnd, sel);
                }
                k => {
                    START.with(|st| {
                        if let Some(st) = st.borrow_mut().as_mut() {
                            let n = st.results.len();
                            if k == 0x28 && st.sel + 1 < n {
                                st.sel += 1;
                            } else if k == 0x26 && st.sel > 0 {
                                st.sel -= 1;
                            }
                        }
                    });
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_START_FILES => {
            let files = Box::from_raw(lparam.0 as *mut Vec<Entry>);
            let open = START.with(|st| {
                if let Some(st) = st.borrow_mut().as_mut() {
                    st.index.extend(*files);
                    st.scanning = false;
                    true
                } else {
                    false
                }
            });
            if open {
                recompute(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let h = hit(hwnd, lparam);
            let changed = START.with(|st| {
                let mut st = st.borrow_mut();
                st.as_mut().is_some_and(|st| {
                    let c = st.hover != h;
                    st.hover = h;
                    c
                })
            });
            if changed {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if let Some(i) = hit(hwnd, lparam) {
                activate(hwnd, i);
            }
            LRESULT(0)
        }
        // Losing focus (click elsewhere) dismisses the menu.
        WM_ACTIVATE if (wparam.0 & 0xFFFF) == 0 => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            start_edit::exit();
            surface::release(surface::Slot::Start);
            START.with(|st| {
                if let Some(mut st) = st.borrow_mut().take() {
                    for (_, h) in st.icons.drain() {
                        if !h.is_invalid() {
                            let _ = DestroyIcon(h);
                        }
                    }
                    logo::clear_cache();
                    let _ = DeleteObject(st.brush.into());
                }
            });
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
