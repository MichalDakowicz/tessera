//! The Start menu search box: tessera's own hint text, and the box's painting on the alpha path.
//!
//! The hint ("Search apps, files and folders") is drawn by tessera, not the system cue banner,
//! whenever the box is empty and no IME composition is in progress. On the opaque default the
//! control paints itself and the hint goes on top, clipped to the update region. On the alpha
//! path (frame extended into the client area) plain GDI leaves alpha 0, so the control's
//! WM_PAINT is replaced: it renders through `WM_PRINTCLIENT` into a buffered-paint DIB over the
//! field colour, the hint is added, the DIB alpha is forced to 255 and the result presented.

use super::*;
use std::cell::Cell;
use windows::Win32::UI::Controls::{
    BeginBufferedPaint, BufferedPaintInit, BufferedPaintSetAlpha, BufferedPaintUnInit, EndBufferedPaint,
    BPBF_TOPDOWNDIB,
};

const PRF_CLIENT: isize = 0x0000_0004;
const PRF_ERASEBKGND: isize = 0x0000_0008;

thread_local! {
    /// An IME composition is in progress in the search box (the box can be empty meanwhile).
    static COMPOSING: Cell<bool> = const { Cell::new(false) };
    /// BufferedPaintInit succeeded and has not been paired with BufferedPaintUnInit yet.
    static INITED: Cell<bool> = const { Cell::new(false) };
    /// Whether the hint was showing when last checked, to repaint only when that flips.
    static SHOWN: Cell<bool> = const { Cell::new(true) };
}

/// Per-thread buffered paint setup and a fresh hint state; call when the menu opens (on an
/// empty box), pair with `exit`.
pub(crate) fn init() {
    COMPOSING.with(|c| c.set(false));
    SHOWN.with(|c| c.set(true));
    // SAFETY: plain per-thread initialisation, no pointers involved.
    unsafe {
        if BufferedPaintInit().is_ok() {
            INITED.with(|v| v.set(true));
        }
    }
}

pub(crate) fn exit() {
    // SAFETY: pairs the `BufferedPaintInit` of `init`.
    unsafe {
        if INITED.with(|v| v.replace(false)) {
            let _ = BufferedPaintUnInit();
        }
    }
}

/// Whether the box must paint itself through the buffer: only on the alpha path, so the opaque
/// default keeps the control's own painting.
pub(crate) fn wanted() -> bool {
    // The menu's own backdrop (it can fall back to Solid alone); the bar's before the menu has a look.
    let own = super::start::own_backdrop();
    STATE.with(|s| {
        let s = s.borrow();
        alpha_path(s.cfg.theme.opacity, own.unwrap_or_else(|| material::backdrop(&s)))
    })
}

/// Whether the box paints through the buffer: only when the menu window itself is on the alpha
/// path for `backdrop` at `opacity`, so an opaque Start keeps the control's own painting.
pub(crate) fn alpha_path(opacity: u8, backdrop: tessera_core::Backdrop) -> bool {
    material::needs_alpha(opacity, backdrop, false)
}

/// Paint the edit control `hwnd` fully opaque. The control is asked to render into the buffer
/// with `WM_PRINTCLIENT`; no STATE borrow is held across that message.
pub(crate) unsafe fn paint(hwnd: HWND) {
    let bg = rgb(super::start::field_colours().0);
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let rc = client_rect(hwnd);
    let mut buf = HDC::default();
    // SAFETY: `rc` and `buf` are live locals; the buffer is ended before `EndPaint`.
    let pb = BeginBufferedPaint(hdc, &rc, BPBF_TOPDOWNDIB, None, &mut buf);
    if pb == 0 {
        // No buffer: let the control paint straight, as before.
        DefSubclassProc(hwnd, WM_PRINTCLIENT, WPARAM(hdc.0 as usize), LPARAM(PRF_CLIENT | PRF_ERASEBKGND));
    } else {
        fill(buf, &rc, bg);
        DefSubclassProc(hwnd, WM_PRINTCLIENT, WPARAM(buf.0 as usize), LPARAM(PRF_CLIENT));
        hint(buf, hwnd);
        let _ = BufferedPaintSetAlpha(pb, None, 255);
        let _ = EndBufferedPaint(pb, true);
    }
    let _ = EndPaint(hwnd, &ps);
}

/// Draw the search hint into `hdc` (the edit's client area) when the box is empty, in the style's
/// placeholder colour. The system cue banner is not used: its colour cannot be set and it vanishes on focus.
pub(crate) unsafe fn hint(hdc: HDC, hwnd: HWND) {
    if !hint_visible(GetWindowTextLengthW(hwnd), COMPOSING.with(Cell::get)) {
        return;
    }
    let dim = rgb(super::start::field_colours().1);
    let mut r = RECT::default();
    // SAFETY: EM_GETRECT fills the RECT the LPARAM points at; `r` outlives the call.
    SendMessageW(hwnd, 0x00B2, None, Some(LPARAM(&mut r as *mut RECT as isize)));
    // The empty box's caret sits at the formatting rect's left edge; start the hint past it.
    r.left = hint_left(r.left, caret_width(), GetDpiForWindow(hwnd));
    let font = SendMessageW(hwnd, WM_GETFONT, None, None).0;
    let old = SelectObject(hdc, HGDIOBJ(font as *mut c_void));
    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, dim);
    text(hdc, super::start::SEARCH_HINT, &mut r, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);
    SelectObject(hdc, old);
}

/// The system caret width in pixels (SPI_GETCARETWIDTH), 1 when the query fails.
fn caret_width() -> i32 {
    let mut w: u32 = 1;
    // SAFETY: SPI_GETCARETWIDTH writes one DWORD to the pointer; `w` outlives the call.
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETCARETWIDTH, 0, Some(&mut w as *mut u32 as *mut c_void), Default::default())
    };
    if ok.is_ok() {
        w.max(1) as i32
    } else {
        1
    }
}

/// Left edge for the hint text in a box whose text starts at `left`: past a caret `caret` px wide
/// plus a gap of 3 px at 96 DPI scaled to `dpi`, so the blinking caret never covers the hint.
pub(crate) fn hint_left(left: i32, caret: i32, dpi: u32) -> i32 {
    let dpi = if dpi == 0 { 96 } else { dpi as i32 };
    left + caret.max(1) + (3 * dpi + 48) / 96
}

/// Whether the hint belongs in a box holding `len` characters: only when it is empty and no IME
/// composition string is showing in it.
pub(crate) fn hint_visible(len: i32, composing: bool) -> bool {
    len == 0 && !composing
}

/// An IME composition in the box `hwnd` started (`on`) or ended; hide or restore the hint.
pub(crate) unsafe fn set_composing(hwnd: HWND, on: bool) {
    COMPOSING.with(|c| c.set(on));
    sync_hint(hwnd);
}

/// Repaint the box `hwnd` when the hint has to appear or go: the control redraws only the text it
/// changed, which neither erases an old hint nor draws a new one. Call after a text change.
pub(crate) unsafe fn sync_hint(hwnd: HWND) {
    let show = hint_visible(GetWindowTextLengthW(hwnd), COMPOSING.with(Cell::get));
    if SHOWN.with(|c| c.replace(show)) != show {
        // The alpha path paints the whole box opaque itself; the default needs the erase.
        let _ = InvalidateRect(Some(hwnd), None, !wanted());
    }
}

/// WM_PAINT of the box `hwnd` on the opaque default: the control paints itself, then the hint
/// goes over it, clipped to the same update region so text outside it is not drawn twice.
pub(crate) unsafe fn paint_opaque(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // Read the update region before the control's BeginPaint validates it.
    let rgn = CreateRectRgn(0, 0, 0, 0);
    let kind = GetUpdateRgn(hwnd, rgn, false);
    let _ = HideCaret(Some(hwnd));
    let r = DefSubclassProc(hwnd, WM_PAINT, wparam, lparam);
    if kind != NULLREGION && kind != RGN_ERROR {
        let dc = GetDC(Some(hwnd));
        // SAFETY: `rgn` is live (deleted below); SelectClipRgn copies it into the DC. Both are
        // client coordinates of `hwnd`.
        SelectClipRgn(dc, Some(rgn));
        hint(dc, hwnd);
        ReleaseDC(Some(hwnd), dc);
    }
    let _ = ShowCaret(Some(hwnd));
    let _ = DeleteObject(rgn.into());
    r
}

/// Messages after which the control has drawn something itself, outside WM_PAINT: typing, edits,
/// selection (keys, mouse, drag), focus and IME composition. `wparam` is the mouse key state for
/// WM_MOUSEMOVE, which only counts with the left button held (MK_LBUTTON). The caret blink uses
/// the caret API and is not in this list.
pub(crate) fn redraws(msg: u32, wparam: WPARAM) -> bool {
    const WM_CUT: u32 = 0x0300;
    const WM_PASTE: u32 = 0x0302;
    const WM_CLEAR: u32 = 0x0303;
    const WM_UNDO: u32 = 0x0304;
    const EM_SETSEL: u32 = 0x00B1;
    const EM_REPLACESEL: u32 = 0x00C2;
    const WM_IME_COMPOSITION: u32 = 0x010F;
    match msg {
        WM_MOUSEMOVE => wparam.0 & 1 != 0,
        WM_CHAR | WM_KEYDOWN | WM_SETTEXT | WM_SETFOCUS | WM_KILLFOCUS | WM_LBUTTONDOWN | WM_LBUTTONUP
        | WM_LBUTTONDBLCLK | WM_CUT | WM_PASTE | WM_CLEAR | WM_UNDO | EM_SETSEL | EM_REPLACESEL
        | WM_IME_COMPOSITION => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redraw_list() {
        assert!(redraws(WM_CHAR, WPARAM(0x61)));
        assert!(redraws(WM_KILLFOCUS, WPARAM(0)));
        assert!(redraws(0x00B1, WPARAM(0)));
        assert!(redraws(WM_MOUSEMOVE, WPARAM(1)));
        assert!(!redraws(WM_MOUSEMOVE, WPARAM(0)));
        assert!(!redraws(WM_PAINT, WPARAM(0)));
        assert!(!redraws(WM_TIMER, WPARAM(0)));
        assert!(!redraws(0x010E, WPARAM(0)));
    }

    #[test]
    fn an_opaque_start_keeps_the_control_painting() {
        use tessera_core::Backdrop::*;
        assert!(!alpha_path(100, Solid));
        assert!(alpha_path(99, Solid));
        assert!(alpha_path(100, Mica));
        assert!(alpha_path(100, Acrylic));
    }

    #[test]
    fn hint_shows_only_when_empty_and_not_composing() {
        assert!(hint_visible(0, false));
        assert!(!hint_visible(1, false));
        assert!(!hint_visible(0, true));
        assert!(!hint_visible(3, true));
    }

    #[test]
    fn hint_starts_past_the_caret() {
        assert_eq!(hint_left(2, 1, 96), 6);
        assert_eq!(hint_left(2, 1, 120), 7);
        assert_eq!(hint_left(2, 2, 192), 10);
        assert_eq!(hint_left(0, 0, 0), 4);
    }
}
