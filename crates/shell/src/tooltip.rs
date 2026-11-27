//! The bar's one tooltip: a tracking tooltip shown after the system hover delay, with the
//! window title (or pin name) of the button under the pointer, placed just off the bar.

use std::cell::{Cell, RefCell};

use windows::Win32::UI::Controls::{
    InitCommonControlsEx, ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, TOOLTIPS_CLASSW, TTF_ABSOLUTE, TTF_TRACK,
    TTM_ADDTOOLW, TTM_GETBUBBLESIZE, TTM_SETMAXTIPWIDTH, TTM_SETTIPBKCOLOR, TTM_SETTIPTEXTCOLOR, TTM_TRACKACTIVATE,
    TTM_TRACKPOSITION, TTM_UPDATETIPTEXTW, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};

use super::*;
use crate::tip_text::{place, write, Tip};

thread_local! {
    /// The tooltip window, created with the bar.
    static HWND_TIP: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    /// The bar that owns it; the tool is registered on this window.
    static BAR: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static SHOWN: Cell<bool> = const { Cell::new(false) };
    /// NUL terminated text of the tip, reused so hovering does not allocate once it has grown.
    static BUF: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
}

/// The one tool. Its size stops before `lpReserved`: without a ComCtl32 6 manifest the
/// control refuses a TTTOOLINFOW that counts it.
fn tool(bar: HWND, text: *mut u16) -> TTTOOLINFOW {
    TTTOOLINFOW {
        cbSize: std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32,
        uFlags: TTF_TRACK | TTF_ABSOLUTE,
        hwnd: bar,
        uId: 0,
        lpszText: PWSTR(text),
        ..Default::default()
    }
}

/// Create the tooltip owned by `bar`. Without it the bar simply shows no tooltips.
pub(crate) unsafe fn create(bar: HWND) {
    let icc = INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_BAR_CLASSES };
    let _ = InitCommonControlsEx(&icc);
    let Ok(tip) = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        TOOLTIPS_CLASSW,
        None,
        WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX),
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        Some(bar),
        None,
        None,
        None,
    ) else {
        return;
    };
    let mut empty = [0u16];
    let ti = tool(bar, empty.as_mut_ptr());
    // SAFETY: `ti` and the text it points to outlive the call; the control copies both.
    SendMessageW(tip, TTM_ADDTOOLW, None, Some(LPARAM(&ti as *const _ as isize)));
    HWND_TIP.set(tip);
    BAR.set(bar);
}

/// Destroy the tooltip with the bar. Owned windows usually go first; this covers the rest.
pub(crate) unsafe fn destroy() {
    let tip = HWND_TIP.replace(HWND::default());
    if !tip.is_invalid() && IsWindow(Some(tip)).as_bool() {
        let _ = DestroyWindow(tip);
    }
    SHOWN.set(false);
}

/// Hide the tooltip if it is up. No STATE borrow may be held: the control sends messages.
pub(crate) unsafe fn hide() {
    let tip = HWND_TIP.get();
    if !SHOWN.replace(false) || tip.is_invalid() {
        return;
    }
    let ti = tool(BAR.get(), std::ptr::null_mut());
    SendMessageW(tip, TTM_TRACKACTIVATE, Some(WPARAM(0)), Some(LPARAM(&ti as *const _ as isize)));
}

/// WM_MOUSEHOVER: show the tip for the button under the pointer, unless a press or a pin drag
/// is in progress. Returns whether the tip is up.
pub(crate) unsafe fn show(bar: HWND, wparam: WPARAM) -> bool {
    let tip = HWND_TIP.get();
    if tip.is_invalid() || wparam.0 as u32 & pointer::MK_LBUTTON != 0 {
        return false;
    }
    let Some((kind, edge, colours, font, max_w, gap)) = STATE.with(|s| {
        let s = s.borrow();
        let busy = s.pointer.pressed.is_some() || s.drag.is_some();
        let k = s.pointer.hover.filter(|_| !busy)?;
        let colours = (rgb(s.pal.menu_bg), rgb(s.pal.menu_text));
        Some((k, s.cfg.taskbar.position, colours, s.font, sc(&s, 420), sc(&s, 6)))
    }) else {
        return false;
    };
    let mut buf = BUF.take();
    fill_text(&mut buf, kind);
    let Some(btn) = button_screen_rect(bar, kind).filter(|_| buf.len() > 1) else {
        BUF.set(buf);
        return false;
    };
    // No borrow is held from here: each SendMessageW runs the control's window procedure.
    let ti = tool(bar, buf.as_mut_ptr());
    let lp = LPARAM(&ti as *const _ as isize);
    SendMessageW(tip, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(0)));
    SendMessageW(tip, TTM_SETTIPBKCOLOR, Some(WPARAM(colours.0 .0 as usize)), None);
    SendMessageW(tip, TTM_SETTIPTEXTCOLOR, Some(WPARAM(colours.1 .0 as usize)), None);
    SendMessageW(tip, TTM_SETMAXTIPWIDTH, None, Some(LPARAM(max_w as isize)));
    SendMessageW(tip, TTM_UPDATETIPTEXTW, None, Some(lp));
    let size = SendMessageW(tip, TTM_GETBUBBLESIZE, None, Some(lp)).0 as u32;
    let (w, h) = ((size & 0xFFFF) as i32, (size >> 16) as i32);
    let (x, y) = place(edge, btn, (w, h), work_area(bar), gap);
    let pos = (x as u16 as u32 | (y as u16 as u32) << 16) as isize;
    SendMessageW(tip, TTM_TRACKPOSITION, None, Some(LPARAM(pos)));
    SendMessageW(tip, TTM_TRACKACTIVATE, Some(WPARAM(1)), Some(lp));
    BUF.set(buf);
    SHOWN.set(true);
    true
}

/// The text for `kind` into `out`, NUL terminated, or just the NUL when it has none.
unsafe fn fill_text(out: &mut Vec<u16>, kind: Kind) {
    if kind == Kind::Clock {
        clock_date(out);
        return;
    }
    STATE.with(|s| {
        let s = s.borrow();
        let g = Groups::of(&s);
        let n = g.of_kind(kind).len();
        let title = labels::title_win(&s.wins, s.active, kind, &g).map(|j| s.wins[j].title.as_str());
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

/// Work area of the bar's monitor.
unsafe fn work_area(bar: HWND) -> RECT {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST), &mut mi);
    mi.rcWork
}
