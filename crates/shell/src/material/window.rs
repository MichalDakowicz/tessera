//! Win32 window operations behind the material: DWM attributes, the accent policy, the
//! extended frame and `WS_BORDER`.

use super::paint::{bg_alpha, dwm_corner};
use super::Inputs;
use crate::*;
use tessera_core::Backdrop;
use windows::core::s;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::GetProcAddress;
use windows::Win32::UI::Controls::MARGINS;

/// `DwmSetWindowAttribute` with a `u32`-sized value; true when the system accepted it.
///
/// # Safety
///
/// `hwnd` must be a live window handle on this thread.
pub(super) unsafe fn set_attr(hwnd: HWND, attr: DWMWINDOWATTRIBUTE, v: i32) -> bool {
    // SAFETY: `v` is a live 4 byte value of the size passed.
    DwmSetWindowAttribute(hwnd, attr, &v as *const i32 as *const c_void, 4).is_ok()
}

#[repr(C)]
struct AccentPolicy {
    state: u32,
    flags: u32,
    /// 0xAABBGGRR tint laid over the blur.
    gradient: u32,
    animation: u32,
}

#[repr(C)]
struct CompositionData {
    attrib: u32,
    data: *mut c_void,
    size: usize,
}

const ACCENT_DISABLED: u32 = 0;
const ACCENT_ACRYLIC: u32 = 4;
const WCA_ACCENT_POLICY: u32 = 19;

/// Set the undocumented accent policy of `hwnd` (user32 `SetWindowCompositionAttribute`, looked
/// up at run time so a Windows without it only loses the effect). `gradient` is 0xAABBGGRR.
/// This is the route that blurs a window which is never active, unlike the system backdrop.
/// Returns false when the call is missing or fails.
///
/// # Safety
///
/// `hwnd` must be a live window owned by this thread.
unsafe fn set_accent(hwnd: HWND, state: u32, gradient: u32) -> bool {
    type Swca = unsafe extern "system" fn(HWND, *mut CompositionData) -> BOOL;
    let Ok(user32) = GetModuleHandleW(w!("user32.dll")) else { return false };
    let Some(f) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) else { return false };
    // SAFETY: the export has exactly this signature (documented by common usage; the struct
    // layouts match winuser's WINDOWCOMPOSITIONATTRIBDATA and ACCENT_POLICY).
    let f: Swca = std::mem::transmute(f);
    let mut policy = AccentPolicy { state, flags: 2, gradient, animation: 0 };
    // SAFETY (the call below): `policy` outlives it and `size` is its byte size; `hwnd` is a
    // live window of this thread and the call copies the data.
    let mut d = CompositionData {
        attrib: WCA_ACCENT_POLICY,
        data: &mut policy as *mut AccentPolicy as *mut c_void,
        size: std::mem::size_of::<AccentPolicy>(),
    };
    f(hwnd, &mut d).as_bool()
}

/// Margins that extend the frame over the whole client area (-1) or not at all (0).
///
/// # Safety
///
/// `hwnd` must be a live window handle and `margins` is a live stack local.
pub(super) unsafe fn extend(hwnd: HWND, m: i32) {
    let margins = MARGINS { cxLeftWidth: m, cxRightWidth: m, cyTopHeight: m, cyBottomHeight: m };
    let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
}

/// Undo the extended frame (the alpha DIB could not be made, so an opaque bitmap is going out).
///
/// # Safety
///
/// `hwnd` must be null or a live window handle.
pub(crate) unsafe fn unextend(hwnd: HWND) {
    if !hwnd.0.is_null() {
        extend(hwnd, 0);
    }
}

/// Extend the frame again after `unextend`, once the alpha DIBs can be made again.
///
/// # Safety
///
/// `hwnd` must be null or a live window handle.
pub(crate) unsafe fn reextend(hwnd: HWND) {
    if !hwnd.0.is_null() {
        extend(hwnd, -1);
    }
}

/// Set the window attributes for `kind` and report whether the system accepted all that the
/// backdrop needs. Solid needs nothing from the system, so it always succeeds.
///
/// # Safety
///
/// `hwnd` must be a live window owned by this thread.
pub(super) unsafe fn set_backdrop(hwnd: HWND, kind: Backdrop, i: &Inputs) -> bool {
    // The accent tint is the bar colour at the opacity rule; an alpha of 0 misrenders on some
    // builds, so it is at least 1.
    let a = u32::from(bg_alpha(kind, i.opacity)).max(1);
    let tint = (a << 24) | ((i.color & 0xFF) << 16) | (i.color & 0xFF00) | ((i.color >> 16) & 0xFF);
    let acrylic = kind == Backdrop::Acrylic;
    let accent = set_accent(hwnd, if acrylic { ACCENT_ACRYLIC } else { ACCENT_DISABLED }, tint) || !acrylic;
    set_attr(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, i.dark as i32);
    let rounded = i.floating && kind != Backdrop::Solid;
    let corner = if rounded { dwm_corner(i.radius) } else { DWMWCP_DEFAULT };
    let corner_ok = set_attr(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, corner.0) || !rounded;
    let sbt = if kind == Backdrop::Mica { DWMSBT_MAINWINDOW } else { DWMSBT_NONE };
    let sbt_ok = set_attr(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, sbt.0) || kind != Backdrop::Mica;
    accent && corner_ok && sbt_ok
}

/// `style` with `WS_BORDER` set or cleared.
pub(super) fn with_border(style: isize, on: bool) -> isize {
    if on {
        style | WS_BORDER.0 as isize
    } else {
        style & !(WS_BORDER.0 as isize)
    }
}

/// Give a popup / Start window its `WS_BORDER` on the opaque path, and take it off on the alpha
/// path, where the outline is drawn into the frame instead. The border lies outside the client
/// area, so the window is resized around the client: an open window keeps the same client
/// rectangle on screen (a live switch to Solid would otherwise cost it a pixel per edge).
///
/// # Safety
///
/// `hwnd` must be a live popup or Start window owned by this thread.
pub(super) unsafe fn border(hwnd: HWND, on: bool) {
    let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
    let new = with_border(style, on);
    if new == style {
        return;
    }
    // The client rectangle in screen coordinates, read before the style changes.
    let mut client = RECT::default();
    let mut origin = POINT::default();
    // SAFETY: `client` and `origin` are live locals the calls fill in.
    let known = GetClientRect(hwnd, &mut client).is_ok() && ClientToScreen(hwnd, &mut origin).as_bool();
    SetWindowLongPtrW(hwnd, GWL_STYLE, new);
    let mut flags = SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE;
    let mut outer = RECT::default();
    if known && client.right > 0 && client.bottom > 0 {
        outer =
            RECT { left: origin.x, top: origin.y, right: origin.x + client.right, bottom: origin.y + client.bottom };
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
        // SAFETY: `outer` is a live local the call grows to the window rectangle.
        let ok = windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi(
            &mut outer,
            WINDOW_STYLE(new as u32),
            false,
            ex,
            GetDpiForWindow(hwnd),
        );
        if ok.is_err() {
            outer = RECT::default();
        }
    }
    if outer.right > outer.left {
        let (w, h) = (outer.right - outer.left, outer.bottom - outer.top);
        let _ = SetWindowPos(hwnd, None, outer.left, outer.top, w, h, flags);
    } else {
        flags |= SWP_NOMOVE | SWP_NOSIZE;
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, flags);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn border_bit_is_set_and_cleared_alone() {
        let base = (WS_POPUP.0 | WS_CLIPCHILDREN.0) as isize;
        let on = with_border(base, true);
        assert_eq!(on, base | WS_BORDER.0 as isize);
        assert_eq!(with_border(on, true), on);
        assert_eq!(with_border(on, false), base);
        assert_eq!(with_border(base, false), base);
    }
}
