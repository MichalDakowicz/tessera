//! The Start menu search box on the alpha path. The EDIT control paints with plain GDI, which
//! leaves alpha 0 in a window whose frame is extended into the client area (DWM then shows the
//! box see-through or additive, and dark text on it vanishes). So its WM_PAINT is replaced: the
//! control renders itself through `WM_PRINTCLIENT` into a buffered-paint DIB over the menu
//! colour, the alpha of that DIB is forced to 255, and the result is presented. Text, caret
//! line and cue banner are all drawn by the control itself, just into an opaque surface.

use super::*;
use windows::Win32::UI::Controls::{
    BeginBufferedPaint, BufferedPaintInit, BufferedPaintSetAlpha, BufferedPaintUnInit, EndBufferedPaint,
    BPBF_TOPDOWNDIB,
};

const PRF_CLIENT: isize = 0x0000_0004;
const PRF_ERASEBKGND: isize = 0x0000_0008;

/// Per-thread buffered paint setup; call when the menu opens, pair with `exit`.
pub(crate) fn init() {
    // SAFETY: plain per-thread initialisation, no pointers involved.
    unsafe {
        let _ = BufferedPaintInit();
    }
}

pub(crate) fn exit() {
    // SAFETY: pairs the `BufferedPaintInit` of `init`.
    unsafe {
        let _ = BufferedPaintUnInit();
    }
}

/// Whether the box must paint itself through the buffer: only on the alpha path, so the opaque
/// default keeps the control's own painting.
pub(crate) fn wanted() -> bool {
    STATE.with(|s| material::alpha_on(&s.borrow(), false))
}

/// Paint the edit control `hwnd` fully opaque. The control is asked to render into the buffer
/// with `WM_PRINTCLIENT`; no STATE borrow is held across that message.
pub(crate) unsafe fn paint(hwnd: HWND) {
    let bg = STATE.with(|s| rgb(super::start::field_bg(&s.borrow().pal)));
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
        let _ = BufferedPaintSetAlpha(pb, None, 255);
        let _ = EndBufferedPaint(pb, true);
    }
    let _ = EndPaint(hwnd, &ps);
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
    const WM_IME_ENDCOMPOSITION: u32 = 0x010E;
    const WM_IME_COMPOSITION: u32 = 0x010F;
    match msg {
        WM_MOUSEMOVE => wparam.0 & 1 != 0,
        WM_CHAR
        | WM_KEYDOWN
        | WM_SETTEXT
        | WM_SETFOCUS
        | WM_KILLFOCUS
        | WM_LBUTTONDOWN
        | WM_LBUTTONUP
        | WM_LBUTTONDBLCLK
        | WM_CUT
        | WM_PASTE
        | WM_CLEAR
        | WM_UNDO
        | EM_SETSEL
        | EM_REPLACESEL
        | WM_IME_COMPOSITION
        | WM_IME_ENDCOMPOSITION => true,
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
    }
}
