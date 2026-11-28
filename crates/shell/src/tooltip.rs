//! The bar's one tooltip: tessera's own small window, shown after the system hover delay with
//! the window title (or pin name) of the button under the pointer, placed just off the bar.
//! The Start footer's buttons reuse it through `show_text`.
//! Drawn by tessera rather than the common controls tooltip, which crashes in ComCtl32 5.82.

use std::cell::{Cell, RefCell};

use super::*;
use crate::tip_text::{may_show, place, size, write, Busy, Tip};

const TIP_CLASS: PCWSTR = w!("TesseraTip");

/// What the tip paints, captured when it is shown so painting needs no STATE borrow.
#[derive(Clone, Copy, Default)]
struct Look {
    bg: COLORREF,
    text: COLORREF,
    edge: COLORREF,
    font: HFONT,
    pad: (i32, i32),
}

thread_local! {
    /// The tooltip window, created with the bar.
    static HWND_TIP: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static SHOWN: Cell<bool> = const { Cell::new(false) };
    static LOOK: Cell<Look> = Cell::new(Look::default());
    /// NUL terminated text of the tip, reused so hovering does not allocate once it has grown.
    static BUF: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
}

/// Register the class and create the hidden tip owned by `bar`. Without it the bar simply
/// shows no tooltips.
pub(crate) unsafe fn create(bar: HWND) {
    let Ok(hinst) = GetModuleHandleW(None) else { return };
    let wc = WNDCLASSW {
        lpfnWndProc: Some(tip_proc),
        hInstance: hinst.into(),
        lpszClassName: TIP_CLASS,
        ..Default::default()
    };
    RegisterClassW(&wc);
    // Click-through, never activated: the bar keeps the pointer and the foreground app focus.
    let Ok(tip) = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
        TIP_CLASS,
        None,
        WS_POPUP,
        0,
        0,
        0,
        0,
        Some(bar),
        None,
        Some(hinst.into()),
        None,
    ) else {
        return;
    };
    HWND_TIP.set(tip);
}

/// Destroy the tooltip with the bar. Owned windows usually go first; this covers the rest.
pub(crate) unsafe fn destroy() {
    let tip = HWND_TIP.replace(HWND::default());
    if !tip.is_invalid() && IsWindow(Some(tip)).as_bool() {
        let _ = DestroyWindow(tip);
    }
    SHOWN.set(false);
}

/// Hide the tooltip if it is up. No STATE borrow may be held: hiding sends window messages.
pub(crate) unsafe fn hide() {
    let tip = HWND_TIP.get();
    if !SHOWN.replace(false) || tip.is_invalid() {
        return;
    }
    let _ = ShowWindow(tip, SW_HIDE);
}

/// WM_MOUSEHOVER: show the tip for the button under the pointer, unless a press or a pin drag
/// is in progress or Start or a popup is open (the tip would sit above them). Returns whether
/// the tip is up.
pub(crate) unsafe fn show(bar: HWND, wparam: WPARAM) -> bool {
    let tip = HWND_TIP.get();
    if tip.is_invalid() {
        return false;
    }
    // START and STATE are separate cells; neither borrow outlives its closure.
    let start_open = start::is_open();
    let Some((kind, edge, look)) = STATE.with(|s| {
        let s = s.borrow();
        let ok = may_show(Busy {
            button_down: wparam.0 as u32 & pointer::MK_LBUTTON != 0,
            pressed: s.pointer.pressed.is_some(),
            dragging: s.drag.is_some(),
            start_open,
            popup_open: !s.popup_hwnd.is_invalid(),
        });
        let k = s.pointer.hover.filter(|_| ok)?;
        Some((k, s.cfg.taskbar.position, look(&s)))
    }) else {
        hide();
        return false;
    };
    let mut buf = BUF.take();
<<<<<<< HEAD
    fill_text(&mut buf, kind, client_rect(bar));
    // Measured before the buffer goes back: GetDC and the text extent send no messages.
    let ext = (buf.len() > 1).then(|| text_extent(tip, look.font, &buf[..buf.len() - 1])).flatten();
=======
    fill_text(&mut buf, kind);
>>>>>>> caa0be0 (feat(start): show tooltips on the footer buttons)
    BUF.set(buf);
    let Some(btn) = button_screen_rect(bar, kind) else { return false };
    present(tip, bar, edge, btn, look)
}

/// Show `text` just above `btn` (screen px), a button in the open Start menu `owner`, on that
/// menu's monitor: the footer's gear, power and account. No STATE borrow may be held.
pub(crate) unsafe fn show_text(owner: HWND, btn: RECT, text: &str) -> bool {
    let tip = HWND_TIP.get();
    if tip.is_invalid() {
        return false;
    }
    let look = STATE.with(|s| look(&s.borrow()));
    BUF.with(|b| {
        if let Ok(mut b) = b.try_borrow_mut() {
            write(&mut b, Tip::Text(text));
        }
    });
    present(tip, owner, Edge::Bottom, btn, look)
}

/// The tip's colours, font and padding from the bar palette, with its width cap and its gap.
fn look(s: &State) -> (Look, i32, i32) {
    let p = s.pal;
    let look = Look {
        bg: rgb(p.menu_bg),
        text: rgb(p.menu_text),
        edge: rgb(p.face_edge),
        font: s.font,
        pad: (sc(s, 8), sc(s, 4)),
    };
    (look, sc(s, 360), sc(s, 6))
}

/// Size the tip to the text in `BUF`, place it `gap` off the `edge` side of `btn` inside the
/// work area of `owner`'s monitor and show it. No STATE borrow may be held.
unsafe fn present(tip: HWND, owner: HWND, edge: Edge, btn: RECT, (look, max_w, gap): (Look, i32, i32)) -> bool {
    // GetDC and the text extent send no messages.
    let ext = BUF.with(|b| {
        let b = b.try_borrow().ok()?;
        (b.len() > 1).then(|| text_extent(tip, look.font, &b[..b.len() - 1])).flatten()
    });
    let Some(ext) = ext else { return false };
    let (w, h) = size(ext, look.pad, max_w);
    let (x, y) = place(edge, btn, (w, h), work_area(owner), gap);
    LOOK.set(look);
    // No borrow is held: SetWindowPos sends the tip its position and show messages.
    let shown = SetWindowPos(tip, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW).is_ok();
    let _ = InvalidateRect(Some(tip), None, false);
    SHOWN.set(shown);
    shown
}

/// Width and height of `text` in `font`, px, on the tip's DC, which is released again.
unsafe fn text_extent(tip: HWND, font: HFONT, text: &[u16]) -> Option<(i32, i32)> {
    let hdc = GetDC(Some(tip));
    if hdc.is_invalid() {
        return None;
    }
    let old = SelectObject(hdc, font.into());
    let mut sz = SIZE::default();
    let ok = GetTextExtentPoint32W(hdc, text, &mut sz).as_bool();
    SelectObject(hdc, old);
    ReleaseDC(Some(tip), hdc);
    ok.then_some((sz.cx, sz.cy))
}

/// The tip's window procedure: paints itself, lets clicks through, never activates.
unsafe extern "system" fn tip_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Background, a 1 px edge and the single line of text, ellipsed when it does not fit. Small
/// enough to paint straight to the window without a back buffer.
unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let c = client_rect(hwnd);
    let look = LOOK.get();
    fill(hdc, &c, look.edge);
    let mut inner = RECT { left: c.left + 1, top: c.top + 1, right: c.right - 1, bottom: c.bottom - 1 };
    fill(hdc, &inner, look.bg);
    let old = SelectObject(hdc, look.font.into());
    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, look.text);
    inner.left += look.pad.0;
    inner.right -= look.pad.0;
    BUF.with(|b| {
        // DrawTextW leaves the text as it is without DT_MODIFYSTRING; it needs `&mut` only.
        let Ok(mut b) = b.try_borrow_mut() else { return };
        let n = b.len();
        if n > 1 {
            let flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
            DrawTextW(hdc, &mut b[..n - 1], &mut inner, flags);
        }
    });
    SelectObject(hdc, old);
    let _ = EndPaint(hwnd, &ps);
}

/// The text for `kind` into `out`, NUL terminated, or just the NUL when it has none.
unsafe fn fill_text(out: &mut Vec<u16>, kind: Kind, client: RECT) {
    if kind == Kind::Clock {
        clock_date(out);
        return;
    }
    with_bar_layout(client, |s, layout| {
        let g = &layout.groups;
        let n = g.of_kind(kind).len();
        let title = labels::title_win(&s.wins, s.active, kind, g).map(|j| s.wins[j].title.as_str());
        let tip = match kind {
            Kind::Start => Tip::Start,
            Kind::Overflow => Tip::Overflow,
            Kind::Pin(i) => Tip::Button { title, count: n, name: s.pins.get(i).map_or("", |p| p.label.as_str()) },
            Kind::Win(_) => Tip::Button { title, count: n, name: "" },
            Kind::Clock => Tip::Text(""),
        };
        write(out, tip);
    });
}

/// Today's long date in the user's format, for the clock.
unsafe fn clock_date(out: &mut Vec<u16>) {
    use windows::Win32::Globalization::{GetDateFormatEx, DATE_LONGDATE};
    let now = GetLocalTime();
    let mut d = [0u16; 128];
    let n = GetDateFormatEx(None, DATE_LONGDATE, Some(&now), None, Some(&mut d), None);
    write(out, Tip::Text(""));
    if n > 1 {
        out.clear();
        out.extend_from_slice(&d[..n as usize]);
    }
}

/// Work area of the monitor `hwnd` is on.
unsafe fn work_area(hwnd: HWND) -> RECT {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
    mi.rcWork
}
