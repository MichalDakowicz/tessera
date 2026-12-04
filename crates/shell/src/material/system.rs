//! Whether Windows will blur a backdrop right now. With transparency effects off, a high
//! contrast theme on, or DWM blending its colours opaque, DWM accepts every Acrylic and Mica
//! request (each call succeeds) but draws the material's opaque fallback colour, which ignores
//! the configured opacity. tessera then asks for Solid at that opacity instead, so the bar,
//! popups and Start keep the translucency the user set.

use tessera_core::Backdrop;
use windows::core::w;
use windows::core::BOOL;
use windows::Win32::Graphics::Dwm::DwmGetColorizationColor;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

/// The Windows settings that decide whether DWM blurs.
#[derive(Clone, Copy)]
pub(crate) struct Blur {
    /// Settings > Personalisation > Colours > Transparency effects.
    pub transparency: bool,
    /// A high contrast theme is on.
    pub high_contrast: bool,
    /// DWM reports an opaque colour blend (`DwmGetColorizationColor`).
    pub opaque_blend: bool,
}

/// The backdrop to ask DWM for: `want`, or Solid when DWM would only draw the fallback colour.
pub(crate) fn resolve(want: Backdrop, b: Blur) -> Backdrop {
    let blurs = b.transparency && !b.high_contrast && !b.opaque_blend;
    if want == Backdrop::Solid || blurs {
        want
    } else {
        Backdrop::Solid
    }
}

/// `resolve` with the live Windows settings. Solid reads nothing, so the default costs nothing.
/// Plain registry, system parameter and DWM reads: nothing is pumped.
///
/// # Safety
///
/// Only reads into live stack locals (see the helpers).
pub(crate) unsafe fn allowed(want: Backdrop) -> Backdrop {
    if want == Backdrop::Solid {
        return want;
    }
    resolve(
        want,
        Blur { transparency: transparency_on(), high_contrast: high_contrast_on(), opaque_blend: opaque_blend() },
    )
}

/// Transparency effects, from the registry. Missing reads as on, the Windows default.
///
/// # Safety
///
/// Passes static `w!` strings to `hkcu_dword`.
unsafe fn transparency_on() -> bool {
    crate::theme::hkcu_dword(
        w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
        w!("EnableTransparency"),
    )
    .is_none_or(|v| v != 0)
}

/// A high contrast theme is on. A failed read counts as off.
///
/// # Safety
///
/// `hc` is a live stack local whose `cbSize` is its own size, as `SPI_GETHIGHCONTRAST` needs.
unsafe fn high_contrast_on() -> bool {
    let mut hc = HIGHCONTRASTW { cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    SystemParametersInfoW(
        SPI_GETHIGHCONTRAST,
        hc.cbSize,
        Some(&mut hc as *mut HIGHCONTRASTW as *mut _),
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
    )
    .is_ok()
        && hc.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// DWM blends its colours opaque, so it draws no blur. A failed call counts as not opaque.
///
/// # Safety
///
/// `color` and `opaque` are live stack locals.
unsafe fn opaque_blend() -> bool {
    let mut color = 0u32;
    let mut opaque = BOOL(0);
    DwmGetColorizationColor(&mut color, &mut opaque).is_ok() && opaque.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_needs_transparency_no_high_contrast_and_a_translucent_blend() {
        use Backdrop::*;
        let on = Blur { transparency: true, high_contrast: false, opaque_blend: false };
        for b in [Solid, Acrylic, Mica] {
            assert_eq!(resolve(b, on), b);
            assert_eq!(resolve(b, Blur { transparency: false, ..on }), Solid);
            assert_eq!(resolve(b, Blur { high_contrast: true, ..on }), Solid);
            assert_eq!(resolve(b, Blur { opaque_blend: true, ..on }), Solid);
        }
    }
}
