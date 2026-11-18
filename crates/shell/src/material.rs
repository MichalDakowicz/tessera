//! Bar, popup and Start menu material: opacity, Acrylic and Mica backdrops, and the floating
//! shape. Nothing here runs for the default (Solid, 100 %, not floating): that keeps the plain
//! opaque GDI path and the window attributes untouched.
//!
//! Present choice: the frame goes into a window with its frame extended over the whole client
//! area (`DwmExtendFrameIntoClientArea`), by BitBlt of a premultiplied DIB (see `surface.rs`).
//! DWM then composes that bitmap with its alpha over the system backdrop, which is the only way
//! the DWM Acrylic and Mica backdrops can sit under our own drawing. `UpdateLayeredWindow`
//! would give alpha too, but a layered window cannot take a system backdrop.

use super::surface::Spec;
use super::*;
use tessera_core::Backdrop;
use windows::Win32::Graphics::Dwm::*;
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
        bg_a: bg_alpha(t.backdrop, t.opacity),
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

/// Bring `hwnd`'s DWM attributes in line with the config. `bar` is the taskbar itself; popups
/// and the Start menu pass false. Back to Solid 100 % (and not floating) this restores the
/// defaults, so the window is exactly as it was before any of this existed. No STATE borrow is
/// held across the DWM calls.
pub(crate) unsafe fn apply(hwnd: HWND, bar: bool) {
    let (backdrop, alpha, dark, radius, floating) = STATE.with(|s| {
        let s = s.borrow();
        let shaped = bar && s.cfg.taskbar.floating;
        (
            s.cfg.theme.backdrop,
            needs_alpha(&s.cfg.theme, shaped),
            s.pal.dark,
            sc(&s, s.cfg.theme.corner_radius as i32),
            shaped,
        )
    });
    set_attr(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, dark as i32);
    let corner = if floating && backdrop != Backdrop::Solid { dwm_corner(radius) } else { DWMWCP_DEFAULT };
    set_attr(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, corner.0);
    let (kind, m) = match (alpha, backdrop) {
        (false, _) => (DWMSBT_AUTO, 0),
        (true, Backdrop::Solid) => (DWMSBT_NONE, -1),
        (true, Backdrop::Acrylic) => (DWMSBT_TRANSIENTWINDOW, -1),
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
