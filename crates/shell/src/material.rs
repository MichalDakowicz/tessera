//! Bar, popup and Start menu material: opacity, Acrylic and Mica backdrops, and the floating
//! shape. Nothing here runs for the default (Solid, 100 %, not floating): that keeps the plain
//! opaque GDI path and the window attributes untouched.
//!
//! Present choice: the frame goes into a window with its frame extended over the whole client
//! area (`DwmExtendFrameIntoClientArea`), by BitBlt of a premultiplied DIB (see `surface.rs`).
//! DWM then composes that bitmap with its alpha over the system backdrop, which is the only way
//! the DWM Acrylic and Mica backdrops can sit under our own drawing. `UpdateLayeredWindow`
//! would give alpha too, but a layered window cannot take a system backdrop.
//!
//! Acrylic does not use the system backdrop: DWM keeps that in its solid inactive fallback for a
//! window that is never active, like the bar. The accent policy (`set_accent`) blurs anyway.

use super::surface::Spec;
use super::*;
use tessera_core::Backdrop;
use windows::core::s;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::GetProcAddress;
use windows::Win32::UI::Controls::MARGINS;

/// Fill alpha (0..=255) of the background for a backdrop at `opacity` percent. Solid uses the
/// opacity itself. With Acrylic or Mica the material shows through, so our fill is the opacity
/// minus 30: 100 % is a 70 % tint over the material, 30 % is the pure material.
pub(crate) fn bg_alpha(backdrop: Backdrop, opacity: u8) -> u8 {
    let pct = match backdrop {
        Backdrop::Solid => opacity,
        _ => opacity.saturating_sub(30),
    }
    .min(100);
    ((u32::from(pct) * 255 + 50) / 100) as u8
}

/// Alpha of the DIB background. Acrylic is tinted by the accent policy (see `set_accent`), so
/// the DIB leaves it clear to avoid tinting twice; the other modes tint with the DIB itself.
pub(crate) fn dib_alpha(backdrop: Backdrop, opacity: u8) -> u8 {
    if backdrop == Backdrop::Acrylic {
        0
    } else {
        bg_alpha(backdrop, opacity)
    }
}

/// Whether a surface needs the alpha path. `shaped` is the floating bar's rounded outline.
pub(crate) fn needs_alpha(t: &tessera_core::Theme, shaped: bool) -> bool {
    t.backdrop != Backdrop::Solid || t.opacity < 100 || shaped
}

/// The alpha-path description for the bar (`bar`) or a popup / Start menu, or None for the
/// opaque path.
pub(crate) fn spec(s: &State, bar: bool) -> Option<Spec> {
    let t = &s.cfg.theme;
    let shaped = bar && s.cfg.taskbar.floating;
    if !needs_alpha(t, shaped) {
        return None;
    }
    let p = &s.pal;
    Some(Spec {
        bg: if bar { p.bar_bg } else { p.menu_bg },
        bg_a: dib_alpha(t.backdrop, t.opacity),
        border: p.face_edge,
        round: shaped.then(|| corner_px(s)),
    })
}

/// Corner radius of the floating bar in px. With a backdrop the DWM clips the material to its
/// own rounding (see `apply`), so the outline follows that instead of the setting.
pub(crate) fn corner_px(s: &State) -> i32 {
    let r = sc(s, s.cfg.theme.corner_radius as i32);
    if s.cfg.theme.backdrop == Backdrop::Solid {
        r
    } else {
        match dwm_corner(r) {
            DWMWCP_ROUND => sc(s, 8),
            DWMWCP_ROUNDSMALL => sc(s, 4),
            _ => 0,
        }
    }
}

fn dwm_corner(r: i32) -> DWM_WINDOW_CORNER_PREFERENCE {
    match r {
        0 => DWMWCP_DONOTROUND,
        1..=5 => DWMWCP_ROUNDSMALL,
        _ => DWMWCP_ROUND,
    }
}

/// `DwmSetWindowAttribute` with a `u32`-sized value; failures (older Windows) are ignored.
unsafe fn set_attr(hwnd: HWND, attr: DWMWINDOWATTRIBUTE, v: i32) {
    // SAFETY: `v` is a live 4 byte value of the size passed.
    let _ = DwmSetWindowAttribute(hwnd, attr, &v as *const i32 as *const c_void, 4);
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
unsafe fn set_accent(hwnd: HWND, state: u32, gradient: u32) {
    type Swca = unsafe extern "system" fn(HWND, *mut CompositionData) -> BOOL;
    let Ok(user32) = GetModuleHandleW(w!("user32.dll")) else { return };
    let Some(f) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) else { return };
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
    let _ = f(hwnd, &mut d);
}

/// Bring `hwnd`'s DWM attributes in line with the config. `bar` is the taskbar itself; popups
/// and the Start menu pass false. Back to Solid 100 % (and not floating) this restores the
/// defaults, so the window is exactly as it was before any of this existed. No STATE borrow is
/// held across the DWM calls.
pub(crate) unsafe fn apply(hwnd: HWND, bar: bool) {
    let (backdrop, alpha, dark, radius, floating, tint) = STATE.with(|s| {
        let s = s.borrow();
        let shaped = bar && s.cfg.taskbar.floating;
        (
            s.cfg.theme.backdrop,
            needs_alpha(&s.cfg.theme, shaped),
            s.pal.dark,
            sc(&s, s.cfg.theme.corner_radius as i32),
            shaped,
            {
                let c = if bar { s.pal.bar_bg } else { s.pal.menu_bg };
                let a = u32::from(bg_alpha(s.cfg.theme.backdrop, s.cfg.theme.opacity));
                (a << 24) | ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF)
            },
        )
    });
    // Acrylic goes through the accent policy (its tint is the bar colour at the opacity rule);
    // every other mode, including the opaque default, resets it.
    let acrylic = alpha && backdrop == Backdrop::Acrylic;
    set_accent(hwnd, if acrylic { ACCENT_ACRYLIC } else { ACCENT_DISABLED }, tint);
    set_attr(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, dark as i32);
    let corner = if floating && backdrop != Backdrop::Solid { dwm_corner(radius) } else { DWMWCP_DEFAULT };
    set_attr(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, corner.0);
    let (kind, m) = match (alpha, backdrop) {
        (false, _) => (DWMSBT_AUTO, 0),
        (true, Backdrop::Solid) => (DWMSBT_NONE, -1),
        (true, Backdrop::Acrylic) => (DWMSBT_NONE, -1),
        (true, Backdrop::Mica) => (DWMSBT_MAINWINDOW, -1),
    };
    set_attr(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, kind.0);
    let margins = MARGINS { cxLeftWidth: m, cxRightWidth: m, cyTopHeight: m, cyBottomHeight: m };
    let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
    if bar {
        // Make DWM draw the backdrop in its active state although the bar is never activated.
        let _ = SendMessageW(hwnd, WM_NCACTIVATE, Some(WPARAM(1)), Some(LPARAM(-1)));
    }
    let _ = InvalidateRect(Some(hwnd), None, false);
}

/// Re-apply to every tessera window (config or theme changed).
pub(crate) unsafe fn apply_all(bar: HWND) {
    apply(bar, true);
    if let Ok(p) = FindWindowW(POPUP_CLASS, None) {
        apply(p, false);
    }
    start::apply_material();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_per_backdrop() {
        assert_eq!(bg_alpha(Backdrop::Solid, 100), 255);
        assert_eq!(bg_alpha(Backdrop::Solid, 60), 153);
        assert_eq!(bg_alpha(Backdrop::Solid, 30), 77);
        assert_eq!(bg_alpha(Backdrop::Acrylic, 100), 179);
        assert_eq!(bg_alpha(Backdrop::Acrylic, 30), 0);
        assert_eq!(bg_alpha(Backdrop::Mica, 65), 89);
        assert_eq!(bg_alpha(Backdrop::Mica, 10), 0);
    }

    #[test]
    fn acrylic_dib_is_clear_for_the_accent_tint() {
        assert_eq!(dib_alpha(Backdrop::Acrylic, 100), 0);
        assert_eq!(dib_alpha(Backdrop::Mica, 100), 179);
        assert_eq!(dib_alpha(Backdrop::Solid, 60), 153);
    }

    #[test]
    fn default_stays_on_the_opaque_path() {
        let mut t = tessera_core::Theme::default();
        assert!(!needs_alpha(&t, false));
        assert!(needs_alpha(&t, true));
        t.opacity = 99;
        assert!(needs_alpha(&t, false));
        t.opacity = 100;
        t.backdrop = Backdrop::Mica;
        assert!(needs_alpha(&t, false));
    }
}
