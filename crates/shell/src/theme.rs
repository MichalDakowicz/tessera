//! Resolved colours: the registry reads behind "System" theme and accent,
//! the palette recompute on a Windows theme change, and the colour helpers.

use super::*;
use tessera_core::{accent_pill_shade, bar_is_dark, palette, AccentSource, Palette};
use windows::Win32::Graphics::Dwm::DwmGetColorizationColor;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD};

/// The area name a `WM_SETTINGCHANGE` carries. `lparam` is null or points to a
/// NUL terminated UTF-16 string that lives for the duration of the message.
unsafe fn setting_name(lparam: LPARAM) -> Option<String> {
    if lparam.0 == 0 {
        return None;
    }
    PCWSTR(lparam.0 as *const u16).to_string().ok()
}

/// Whether `msg` means the palette and material must be rechecked (see `theme::changed`).
/// `lparam` is read only for `WM_SETTINGCHANGE`, where `setting_name`'s contract holds.
pub(crate) unsafe fn theme_message(msg: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    let name = if msg == WM_SETTINGCHANGE { setting_name(lparam) } else { None };
    theme::changed(msg, wparam.0, name.as_deref())
}

/// 0xRRGGBB to a GDI COLORREF (0x00BBGGRR).
pub(crate) fn rgb(c: u32) -> COLORREF {
    COLORREF(((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF))
}

/// The DWM `AccentColor` value (0xAABBGGRR) as 0xRRGGBB.
pub(crate) fn abgr_to_rgb(v: u32) -> u32 {
    ((v & 0xFF) << 16) | (v & 0xFF00) | ((v >> 16) & 0xFF)
}

/// Read a DWORD from HKCU.
///
/// # Safety
///
/// `subkey` and `name` must be NUL-terminated wide strings, which `w!` guarantees; `v` and `n` are
/// live stack locals of the `u32` size passed to `RegGetValueW`.
pub(crate) unsafe fn hkcu_dword(subkey: PCWSTR, name: PCWSTR) -> Option<u32> {
    let mut v = 0u32;
    let mut n = 4u32;
    let rc = RegGetValueW(
        HKEY_CURRENT_USER,
        subkey,
        name,
        RRF_RT_REG_DWORD,
        None,
        Some(&mut v as *mut u32 as *mut c_void),
        Some(&mut n),
    );
    (rc.0 == 0).then_some(v)
}

/// Windows apps theme: dark unless `SystemUsesLightTheme` is 1 (missing is dark).
///
/// # Safety
///
/// Calls `hkcu_dword` with static NUL-terminated `w!` strings.
pub(crate) unsafe fn system_dark() -> bool {
    hkcu_dword(w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("SystemUsesLightTheme"))
        .is_none_or(|v| v == 0)
}

/// DWM colorization (0xAARRGGBB) as 0xRRGGBB: the alpha byte is dropped.
pub(crate) fn argb_to_rgb(v: u32) -> u32 {
    v & 0x00FF_FFFF
}

/// The Windows accent colour as 0xRRGGBB: the DWM `AccentColor` value, else the DWM
/// colorization colour. (`WM_DWMCOLORIZATIONCOLORCHANGED` carries the same colour in wParam,
/// but the registry is read first for consistency, so wParam is not threaded through.)
///
/// # Safety
///
/// Reads HKCU with static `w!` strings via `hkcu_dword` and falls back to `dwm_colorization`.
pub(crate) unsafe fn system_accent() -> Option<u32> {
    hkcu_dword(w!(r"Software\Microsoft\Windows\DWM"), w!("AccentColor"))
        .map(abgr_to_rgb)
        .or_else(|| dwm_colorization().map(argb_to_rgb))
}

/// # Safety
///
/// `c` and `opaque` are live locals of the exact types expected by `DwmGetColorizationColor`.
unsafe fn dwm_colorization() -> Option<u32> {
    let mut c = 0u32;
    let mut opaque = BOOL(0);
    DwmGetColorizationColor(&mut c, &mut opaque).ok().map(|_| c)
}

/// # Safety
///
/// Reads Windows theme and accent settings via `system_dark` and `system_accent`.
pub(crate) unsafe fn resolve_palette(cfg: &Config) -> Palette {
    let mut p = palette(&cfg.theme, system_dark(), system_accent());
    // The Windows accent draws taskbar pills in its own lighter or darker shade.
    if cfg.theme.accent_source == AccentSource::System {
        if let Some(c) = accent_palette().and_then(|v| accent_pill_shade(&v, bar_is_dark(&p))) {
            p.accent_pill = c;
        }
    }
    p
}

/// The 32-byte `AccentPalette` value: the shades Windows derives from the accent.
///
/// # Safety
///
/// Static NUL-terminated `w!` strings; `v` and `n` are live stack locals of the size passed.
unsafe fn accent_palette() -> Option<[u8; 32]> {
    let mut v = [0u8; 32];
    let mut n = v.len() as u32;
    let rc = RegGetValueW(
        HKEY_CURRENT_USER,
        w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"),
        w!("AccentPalette"),
        RRF_RT_REG_BINARY,
        None,
        Some(v.as_mut_ptr() as *mut c_void),
        Some(&mut n),
    );
    (rc.0 == 0 && n as usize == v.len()).then_some(v)
}

/// Whether a bar message means Windows changed its theme, accent, transparency effects
/// (`ImmersiveColorSet`), system colours or high contrast, so the palette and the material are
/// rechecked. `name` is the area a `WM_SETTINGCHANGE` carries.
pub(crate) fn changed(msg: u32, wparam: usize, name: Option<&str>) -> bool {
    match msg {
        WM_DWMCOLORIZATIONCOLORCHANGED | WM_SYSCOLORCHANGE => true,
        WM_SETTINGCHANGE => wparam == SPI_SETHIGHCONTRAST.0 as usize || name == Some("ImmersiveColorSet"),
        _ => false,
    }
}

/// Windows changed theme or accent: recompute and repaint the bar, an open
/// popup and an open Start menu.
///
/// # Safety
///
/// `hwnd` must be the live bar window on the UI thread; no `STATE` borrow is held across
/// `dark_menu::sync`, `material::apply_all`, or `start::retheme`.
pub(crate) unsafe fn retheme(hwnd: HWND) {
    let pal = STATE.with(|s| resolve_palette(&s.borrow().cfg));
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.pal != pal {
            s.pal = pal;
            s.invalidate_layout();
        }
    });
    dark_menu::sync(pal.dark);
    // The Acrylic tint and the dark-mode attribute follow the palette.
    material::apply_all(hwnd);
    let _ = InvalidateRect(Some(hwnd), None, false);
    popup::repaint();
    start::retheme();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_transparency_and_contrast_changes_recheck() {
        assert!(changed(WM_DWMCOLORIZATIONCOLORCHANGED, 0, None));
        assert!(changed(WM_SYSCOLORCHANGE, 0, None));
        assert!(changed(WM_SETTINGCHANGE, 0, Some("ImmersiveColorSet")));
        assert!(changed(WM_SETTINGCHANGE, SPI_SETHIGHCONTRAST.0 as usize, None));
        assert!(!changed(WM_SETTINGCHANGE, 0, Some("Policy")));
        assert!(!changed(WM_SETTINGCHANGE, SPI_SETWORKAREA.0 as usize, None));
        assert!(!changed(WM_PAINT, 0, None));
    }

    #[test]
    fn rgb_swaps_to_colorref() {
        assert_eq!(rgb(0x22D3EE).0, 0xEED322);
        assert_eq!(rgb(0xFF0000).0, 0x0000FF);
        assert_eq!(rgb(0x1C1C1C).0, 0x1C1C1C);
    }

    #[test]
    fn colorization_drops_alpha() {
        assert_eq!(argb_to_rgb(0xC422D3EE), 0x22D3EE);
    }

    #[test]
    fn accent_abgr_to_rgb() {
        // Registry value 0xFFEED322: A=FF, B=EE, G=D3, R=22.
        assert_eq!(abgr_to_rgb(0xFFEED322), 0x22D3EE);
        assert_eq!(abgr_to_rgb(0xFF0000FF), 0xFF0000);
    }
}
