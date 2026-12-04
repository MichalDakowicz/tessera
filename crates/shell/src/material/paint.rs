//! Paint specs for the material: fill alpha per backdrop, the alpha-path description for the
//! bar, popups and Start, and the floating bar's corner radius.

use crate::popover::corners::Outline;
use crate::surface::Spec;
use crate::*;
use tessera_core::Backdrop;
use windows::Win32::Graphics::Dwm::*;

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

/// The backdrop in force: the configured one, or Solid when the system could not apply it.
pub(crate) fn backdrop(s: &State) -> Backdrop {
    s.effective_backdrop.unwrap_or(s.cfg.theme.backdrop)
}

/// Whether a surface needs the alpha path. `shaped` is the floating bar's rounded outline.
pub(crate) fn needs_alpha(opacity: u8, backdrop: Backdrop, shaped: bool) -> bool {
    backdrop != Backdrop::Solid || opacity < 100 || shaped
}

/// Whether the bar (`bar`) or a popup / Start menu is on the alpha path right now.
pub(crate) fn alpha_on(s: &State, bar: bool) -> bool {
    needs_alpha(s.cfg.theme.opacity, backdrop(s), bar && s.cfg.taskbar.floating)
}

/// The alpha-path description for the bar (`bar`) or a popup / Start menu, or None for the
/// opaque path. Popups and Start get a 1 px outline here instead of `WS_BORDER`, which would
/// draw with alpha 0 under glass.
pub(crate) fn spec(s: &State, bar: bool) -> Option<Spec> {
    if !alpha_on(s, bar) {
        return None;
    }
    let shaped = bar && s.cfg.taskbar.floating;
    let (t, p) = (&s.cfg.theme, &s.pal);
    Some(Spec {
        bg: if bar { p.bar_bg } else { p.menu_bg },
        bg_a: dib_alpha(backdrop(s), t.opacity),
        border: p.face_edge,
        round: if shaped {
            Some(corner_px(s))
        } else if bar {
            None
        } else {
            Some(0)
        },
    })
}

/// The alpha-path description for a popover drawn in `st` whose window got backdrop `got`: its
/// fill `bg` (the flyout fill, or Start's surface) under the content, and the square 1 px
/// outline unless DWM rounds and outlines the window.
pub(crate) fn popover_spec(s: &State, st: &popover::Style, outline: Outline, bg: u32, got: Backdrop) -> Option<Spec> {
    popover_spec_for(s.cfg.theme.opacity, st, outline, bg, got)
}

/// `popover_spec` from plain values, so the choice is unit tested.
fn popover_spec_for(opacity: u8, st: &popover::Style, outline: Outline, bg: u32, got: Backdrop) -> Option<Spec> {
    needs_alpha(opacity, got, false).then(|| Spec {
        bg,
        bg_a: dib_alpha(got, opacity),
        border: st.c.border,
        round: outline.alpha_round(),
    })
}

/// Corner radius of the floating bar in px. With a backdrop the DWM clips the material to its
/// own rounding (see `apply`), so the outline follows that instead of the setting.
pub(crate) fn corner_px(s: &State) -> i32 {
    let r = s.cfg.theme.corner_radius as i32;
    if backdrop(s) == Backdrop::Solid {
        sc(s, r)
    } else {
        match dwm_corner(r) {
            DWMWCP_ROUND => sc(s, 8),
            DWMWCP_ROUNDSMALL => sc(s, 4),
            _ => 0,
        }
    }
}

/// The DWM rounding bucket for a corner radius setting (unscaled, so it does not depend on DPI).
pub(super) fn dwm_corner(r: i32) -> DWM_WINDOW_CORNER_PREFERENCE {
    match r {
        0 => DWMWCP_DONOTROUND,
        1..=5 => DWMWCP_ROUNDSMALL,
        _ => DWMWCP_ROUND,
    }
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
        assert!(!needs_alpha(100, Backdrop::Solid, false));
        assert!(needs_alpha(100, Backdrop::Solid, true));
        assert!(needs_alpha(99, Backdrop::Solid, false));
        assert!(needs_alpha(100, Backdrop::Mica, false));
    }

    #[test]
    fn a_popover_paints_for_the_backdrop_its_window_got() {
        let st = STATE.with(|s| popover::resolve(&s.borrow()));
        let spec = |got| popover_spec_for(70, &st, Outline::Dwm, 0x2C2C2C, got);
        // Acrylic is tinted by DWM, so the DIB is clear; a failed popover is Solid at 70 %.
        assert_eq!(spec(Backdrop::Acrylic).map(|s| s.bg_a), Some(0));
        assert_eq!(spec(Backdrop::Solid).map(|s| s.bg_a), Some(179));
        assert_eq!(spec(Backdrop::Mica).map(|s| (s.bg_a, s.round)), Some((102, None)));
        assert_eq!(popover_spec_for(100, &st, Outline::Own, 1, Backdrop::Solid), None);
        assert_eq!(popover_spec_for(100, &st, Outline::Own, 1, Backdrop::Mica).map(|s| s.round), Some(Some(0)));
    }

    #[test]
    fn corner_bucket_ignores_dpi() {
        assert_eq!(dwm_corner(0), DWMWCP_DONOTROUND);
        assert_eq!(dwm_corner(5), DWMWCP_ROUNDSMALL);
        assert_eq!(dwm_corner(6), DWMWCP_ROUND);
    }
}
