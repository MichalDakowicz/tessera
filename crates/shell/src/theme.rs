//! Resolved colours: the registry reads behind "System" theme and accent,
//! the palette recompute on a Windows theme change, and the colour helpers.

use super::*;
use tessera_core::{palette, Palette};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

/// 0xRRGGBB to a GDI COLORREF (0x00BBGGRR).
pub(crate) fn rgb(c: u32) -> COLORREF {
    COLORREF(((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF))
}

/// The DWM `AccentColor` value (0xAABBGGRR) as 0xRRGGBB.
pub(crate) fn abgr_to_rgb(v: u32) -> u32 {
    ((v & 0xFF) << 16) | (v & 0xFF00) | ((v >> 16) & 0xFF)
}

/// Read a DWORD from HKCU. `subkey` and `name` must be NUL terminated, which
/// `w!` guarantees; the out pointer is a live `u32` of the size passed.
unsafe fn hkcu_dword(subkey: PCWSTR, name: PCWSTR) -> Option<u32> {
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
pub(crate) unsafe fn system_dark() -> bool {
    hkcu_dword(w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("SystemUsesLightTheme"))
        .is_none_or(|v| v == 0)
}

/// The Windows accent colour as 0xRRGGBB, if the DWM key has one.
pub(crate) unsafe fn system_accent() -> Option<u32> {
    hkcu_dword(w!(r"Software\Microsoft\Windows\DWM"), w!("AccentColor")).map(abgr_to_rgb)
}

pub(crate) unsafe fn resolve_palette(cfg: &Config) -> Palette {
    palette(&cfg.theme, system_dark(), system_accent())
}

/// Windows changed theme or accent: recompute and repaint the bar, an open
/// popup and an open Start menu.
pub(crate) unsafe fn retheme(hwnd: HWND) {
    let pal = STATE.with(|s| resolve_palette(&s.borrow().cfg));
    STATE.with(|s| s.borrow_mut().pal = pal);
    let _ = InvalidateRect(Some(hwnd), None, false);
    popup::repaint();
    start::retheme();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_swaps_to_colorref() {
        assert_eq!(rgb(0x22D3EE).0, 0xEED322);
        assert_eq!(rgb(0xFF0000).0, 0x0000FF);
        assert_eq!(rgb(0x1C1C1C).0, 0x1C1C1C);
    }

    #[test]
    fn accent_abgr_to_rgb() {
        // Registry value 0xFFEED322: A=FF, B=EE, G=D3, R=22.
        assert_eq!(abgr_to_rgb(0xFFEED322), 0x22D3EE);
        assert_eq!(abgr_to_rgb(0xFF0000FF), 0xFF0000);
    }
}
