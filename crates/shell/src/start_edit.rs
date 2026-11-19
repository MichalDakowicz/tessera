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
    let bg = STATE.with(|s| rgb(s.borrow().pal.menu_bg));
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
