//! Start menu: a popup with a search box, a pinned tile grid, and ranked
//! results over installed apps plus user-chosen folders.
//!
//! Memory rule: everything here (window, index, icon cache) is created when the
//! menu opens and dropped when it closes. Folder scanning runs on one
//! short-lived thread and posts its result back.

use std::collections::HashMap;
use std::path::Path;
use std::time::UNIX_EPOCH;

use super::*;
use tessera_core::SearchSort;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};

const START_CLASS: PCWSTR = w!("TesseraStart");
const WM_START_FILES: u32 = WM_APP + 2;
const WM_START_KEY: u32 = WM_APP + 3;
const WM_CTLCOLOREDIT: u32 = 0x0133;
const EN_CHANGE: usize = 0x0300;
const EM_SETCUEBANNER: u32 = 0x1501;
const MAX_FILES: usize = 150_000;

struct Entry {
    name: String,
    lname: String,
    path: String,
    is_app: bool,
    mtime: u64,
    size: u64,
}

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

/// The palette changed: give the edit control a brush in the new colour and repaint.
pub unsafe fn retheme() {
    let bg = STATE.with(|s| rgb(s.borrow().pal.menu_bg));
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

// ---------------------------------------------------------------- indexing

fn entry(path: &Path, is_app: bool) -> Option<Entry> {
    let name = if is_app { path.file_stem()? } else { path.file_name()? }.to_string_lossy().into_owned();
    let (mtime, size) = std::fs::metadata(path)
        .ok()
        .map(|m| {
            (m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs()), m.len())
        })
        .unwrap_or((0, 0));
    Some(Entry { lname: name.to_lowercase(), name, path: path.to_string_lossy().into_owned(), is_app, mtime, size })
}

fn scan_apps() -> Vec<Entry> {
    let mut roots = vec![];
    if let Some(p) = std::env::var_os("ProgramData") {
        roots.push(PathBuf::from(p).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Some(p) = std::env::var_os("APPDATA") {
        roots.push(PathBuf::from(p).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    let mut out = vec![];
    let mut stack: Vec<(PathBuf, u32)> = roots.into_iter().map(|r| (r, 0)).collect();
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth < 5 {
                    stack.push((p, depth + 1));
                }
                continue;
            }
            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if matches!(ext.as_str(), "lnk" | "exe" | "url")
                && !p.to_string_lossy().to_lowercase().contains("uninstall")
            {
                out.extend(entry(&p, true));
            }
        }
    }
    out
}

fn scan_files(roots: Vec<String>) -> Vec<Entry> {
    let mut out = vec![];
    let mut stack: Vec<(PathBuf, u32)> = roots.into_iter().map(|r| (PathBuf::from(r), 0)).collect();
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            if out.len() >= MAX_FILES {
                return out;
            }
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name == "node_modules" || name == "target" || name == "$RECYCLE.BIN" {
                continue;
            }
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir && depth < 8 {
                stack.push((p.clone(), depth + 1));
            }
            out.extend(entry(&p, false));
        }
    }
    out
}

// ---------------------------------------------------------------- search

fn subsequence(hay: &str, needle: &str) -> bool {
    let mut it = hay.chars();
    needle.chars().all(|c| it.any(|h| h == c))
}

fn score_word(e: &Entry, q: &str) -> Option<i32> {
    let n = &e.lname;
    let base = if n == q {
        1000
    } else if n.starts_with(q) {
        800
    } else if n.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(q)) {
        600
    } else if n.contains(q) {
        400
    } else if q.len() >= 3 && subsequence(n, q) {
        200
    } else {
        return None;
    };
    Some(base)
}

fn score(e: &Entry, words: &[&str]) -> Option<i32> {
    let mut total = 0;
    for w in words {
        total += score_word(e, w)?;
    }
    Some(total / words.len() as i32 + if e.is_app { 150 } else { 0 } - (e.lname.len() as i32).min(100) / 4)
}

fn search(index: &[Entry], query: &str, sort: SearchSort, limit: usize) -> Vec<usize> {
    let q = query.to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    if words.is_empty() {
        return vec![];
    }
    let mut hits: Vec<(usize, i32)> =
        index.iter().enumerate().filter_map(|(i, e)| score(e, &words).map(|s| (i, s))).collect();
    match sort {
        SearchSort::Relevance => hits.sort_by_key(|a| std::cmp::Reverse(a.1)),
        SearchSort::Name => hits.sort_by(|a, b| index[a.0].lname.cmp(&index[b.0].lname)),
        SearchSort::Recent | SearchSort::Modified => hits.sort_by(|a, b| index[b.0].mtime.cmp(&index[a.0].mtime)),
        SearchSort::Size => hits.sort_by(|a, b| index[b.0].size.cmp(&index[a.0].size)),
    }
    hits.truncate(limit);
    hits.into_iter().map(|h| h.0).collect()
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

unsafe fn icon_for(st: &mut Start, path: &str) -> HICON {
    if st.icons.len() > 96 {
        for (_, h) in st.icons.drain() {
            if !h.is_invalid() {
                let _ = DestroyIcon(h);
            }
        }
        logo::clear_cache();
    }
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
            rgb(s.pal.menu_bg),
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

    let m = STATE.with(|s| metrics(&s.borrow()));
    let Ok(edit) = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("EDIT"),
        w!(""),
        WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0x80), // ES_AUTOHSCROLL
        m.pad,
        m.pad,
        w - m.pad * 2 - 2,
        m.edit_h,
        Some(win),
        None,
        Some(hinst.into()),
        None,
    ) else {
        let _ = DestroyWindow(win);
        return;
    };
    SendMessageW(edit, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
    let cue = wide("Search apps, files and folders");
    SendMessageW(edit, EM_SETCUEBANNER, Some(WPARAM(1)), Some(LPARAM(cue.as_ptr() as isize)));
    let _ = SetWindowSubclass(edit, Some(edit_proc), 1, win.0 as usize);
    start_edit::init();

    let scanning = !paths.is_empty();
    START.with(|st| {
        *st.borrow_mut() = Some(Start {
            win,
            edit,
            index: scan_apps(),
            results: vec![],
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
        WM_KEYDOWN if matches!(wparam.0 as u16, 0x26 | 0x28 | 0x0D | 0x1B) => {
            SendMessageW(parent, WM_START_KEY, Some(wparam), Some(LPARAM(0)));
            return LRESULT(0);
        }
        // Swallow the char for Enter/Esc so the edit does not beep.
        WM_CHAR if matches!(wparam.0, 0x0D | 0x1B) => return LRESULT(0),
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

// ---------------------------------------------------------------- paint

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let c = client_rect(hwnd);
    let spec = STATE.with(|s| material::spec(&s.borrow(), false));
    let frame = surface::begin(surface::Slot::Start, hdc, c.right, c.bottom, spec);
    let mem = frame.mem;
    // Nothing to draw (the menu is already closed): leave the window as it is.
    if !is_open() {
        surface::cancel(frame);
        let _ = EndPaint(hwnd, &ps);
        return;
    }

    for pass in 0..frame.passes() {
        frame.select(pass);
        STATE.with(|s| {
            let s = s.borrow();
            START.with(|st| {
                let mut st = st.borrow_mut();
                let Some(st) = st.as_mut() else { return };
                let p = s.pal;
                let (bg, fg, dim, sel_bg, accent) = (
                    frame.bg(pass, rgb(p.menu_bg)),
                    rgb(p.menu_text),
                    rgb(p.menu_text_dim),
                    rgb(p.menu_sel),
                    rgb(p.accent),
                );
                fill(mem, &c, bg);
                let old = SelectObject(mem, if frame.alpha() { s.font_aa } else { s.font }.into());
                SetBkMode(mem, TRANSPARENT);
                let m = metrics(&s);
                let searching = is_searching(st.edit);
                let px = sc(&s, 28);

                if searching {
                    let shown = st.results.len().min(max_rows(&c, &m));
                    if shown == 0 {
                        let mut r = RECT { left: 0, top: m.top, right: c.right, bottom: m.top + m.row * 2 };
                        SetTextColor(mem, dim);
                        let msg = if st.scanning { "Searching…" } else { "No results" };
                        text(mem, msg, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    }
                    for i in 0..shown {
                        let (name, path, is_app) = {
                            let e = &st.index[st.results[i]];
                            (e.name.clone(), e.path.clone(), e.is_app)
                        };
                        let r = row_rect(i, &c, &m);
                        if st.sel == i || st.hover == Some(i) {
                            fill(mem, &r, sel_bg);
                            if st.sel == i {
                                let bar = RECT {
                                    left: r.left,
                                    top: r.top + sc(&s, 8),
                                    right: r.left + sc(&s, 3),
                                    bottom: r.bottom - sc(&s, 8),
                                };
                                fill(mem, &bar, accent);
                            }
                        }
                        let icon = icon_for(st, &path);
                        draw_icon(mem, icon, &r, px, Some(sc(&s, 14)));
                        let tx = r.left + sc(&s, 14) + px + sc(&s, 12);
                        let mut nr = RECT {
                            left: tx,
                            top: r.top + sc(&s, 6),
                            right: r.right - sc(&s, 12),
                            bottom: r.top + m.row / 2 + sc(&s, 2),
                        };
                        SetTextColor(mem, fg);
                        text(mem, &name, &mut nr, DT_SINGLELINE | DT_END_ELLIPSIS);
                        let mut pr = RECT {
                            left: tx,
                            top: r.top + m.row / 2,
                            right: r.right - sc(&s, 12),
                            bottom: r.bottom - sc(&s, 4),
                        };
                        SetTextColor(mem, dim);
                        let sub = if is_app { format!("App · {path}") } else { path.clone() };
                        text(mem, &sub, &mut pr, DT_SINGLELINE | DT_PATH_ELLIPSIS);
                    }
                } else {
                    let mut hr =
                        RECT { left: m.pad, top: m.top - sc(&s, 4), right: c.right, bottom: m.top + sc(&s, 16) };
                    SetTextColor(mem, dim);
                    text(
                        mem,
                        if s.start_tiles.is_empty() {
                            "Pin items with a Start menu grid in tessera settings"
                        } else {
                            "Pinned"
                        },
                        &mut hr,
                        DT_SINGLELINE,
                    );
                    for (i, t) in s.start_tiles.iter().enumerate() {
                        let r = tile_rect(i, &c, &m);
                        let r = RECT { top: r.top + sc(&s, 20), bottom: r.bottom + sc(&s, 20), ..r };
                        if st.hover == Some(i) {
                            let mut inner = r;
                            let _ = InflateRect(&mut inner, -sc(&s, 4), -sc(&s, 2));
                            fill(mem, &inner, sel_bg);
                        }
                        let icon_r = RECT { bottom: r.top + sc(&s, 56), ..r };
                        draw_icon(mem, t.icon, &icon_r, sc(&s, 32), None);
                        let mut lr = RECT {
                            left: r.left + sc(&s, 4),
                            top: r.top + sc(&s, 56),
                            right: r.right - sc(&s, 4),
                            bottom: r.bottom - sc(&s, 4),
                        };
                        SetTextColor(mem, fg);
                        text(mem, &t.label, &mut lr, DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                    }
                }
                SelectObject(mem, old);
            });
        });
    }
    surface::end(frame, hdc);
    let _ = EndPaint(hwnd, &ps);
}

// ---------------------------------------------------------------- actions

unsafe fn recompute(hwnd: HWND) {
    let c = client_rect(hwnd);
    let rows = STATE.with(|s| max_rows(&c, &metrics(&s.borrow())));
    START.with(|st| {
        if let Some(st) = st.borrow_mut().as_mut() {
            let q = edit_text(st.edit);
            st.results = search(&st.index, &q, st.sort, rows);
            st.sel = 0;
            st.hover = None;
        }
    });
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
            paint(hwnd);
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
            SetBkColor(hdc, rgb(p.menu_bg));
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
