//! Pure colour resolver. All colours are 0xRRGGBB, not Win32 COLORREF.

use crate::theme::{parse_hex, AccentSource, Theme, ThemeMode, DEFAULT_ACCENT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub dark: bool,
    pub opacity: u8,
    pub accent: u32,
    pub bar_bg: u32,
    pub bar_edge: u32,
    pub text: u32,
    pub hover: u32,
    /// A bar button held down under the pointer: between the bar and `hover`.
    pub pressed: u32,
    pub active: u32,
    pub face_edge: u32,
    pub indicator: u32,
    pub indicator_active: u32,
    /// Accent of the Windows-style pill: the accent, or the shade Windows uses for it.
    pub accent_pill: u32,
    pub back_card: u32,
    pub back_card_edge: u32,
    pub menu_bg: u32,
    pub menu_text: u32,
    pub menu_text_dim: u32,
    pub menu_hover: u32,
    pub menu_sel: u32,
}

/// Per channel blend of `a` towards `b` by `pct` percent, rounded.
pub fn mix(a: u32, b: u32, pct: u8) -> u32 {
    let p = u32::from(pct.min(100));
    let ch = |shift: u32| {
        let x = (a >> shift) & 0xFF;
        let y = (b >> shift) & 0xFF;
        ((x * (100 - p) + y * p + 50) / 100) << shift
    };
    ch(16) | ch(8) | ch(0)
}

/// WCAG relative luminance (0..=1) of a 0xRRGGBB colour.
fn luminance(c: u32) -> f64 {
    let lin = |shift: u32| {
        let v = f64::from((c >> shift) & 0xFF) / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(16) + 0.7152 * lin(8) + 0.0722 * lin(0)
}

/// WCAG contrast ratio (1..=21) between two 0xRRGGBB colours.
pub fn contrast(a: u32, b: u32) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// White on a dark background, black on a light one: whichever has the higher WCAG contrast.
fn contrast_text(bg: u32) -> u32 {
    let l = luminance(bg);
    if 1.05 / (l + 0.05) > (l + 0.05) / 0.05 {
        0xFFFFFF
    } else {
        0x000000
    }
}

pub fn palette(theme: &Theme, system_dark: bool, system_accent: Option<u32>) -> Palette {
    let dark = match theme.mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => system_dark,
    };
    let custom = parse_hex(&theme.accent).or_else(|| parse_hex(DEFAULT_ACCENT)).unwrap_or(0x22D3EE);
    let accent = match (theme.accent_source, system_accent) {
        (AccentSource::System, Some(a)) => a,
        _ => custom,
    };
    let pick = |d: u32, l: u32| if dark { d } else { l };
    let mut p = Palette {
        dark,
        opacity: theme.opacity.clamp(30, 100),
        accent,
        bar_bg: pick(0x1C1C1C, 0xF0F0F0),
        bar_edge: pick(0x2D2D2D, 0xD5D5D5),
        text: pick(0xFFFFFF, 0x000000),
        hover: pick(0x242424, 0xE3E3E3),
        pressed: pick(0x202020, 0xEAEAEA),
        active: pick(0x282828, 0xFFFFFF),
        face_edge: pick(0x363636, 0xD0D0D0),
        indicator: pick(0x8E8E8E, 0x707070),
        indicator_active: accent,
        accent_pill: accent,
        back_card: pick(0x242424, 0xE6E6E6),
        back_card_edge: pick(0x363636, 0xC8C8C8),
        menu_bg: pick(0x202020, 0xF3F3F3),
        menu_text: pick(0xFFFFFF, 0x000000),
        menu_text_dim: pick(0xA0A0A0, 0x606060),
        menu_hover: pick(0x404040, 0xD0D0D0),
        menu_sel: pick(0x383838, 0xDCDCDC),
    };
    let fg_set = theme.foreground.as_deref().and_then(parse_hex);
    let bg_set = theme.background.as_deref().and_then(parse_hex);
    if let Some(fg) = fg_set {
        p.text = fg;
    } else if let Some(bg) = bg_set {
        // A custom bar colour with no text colour: pick the text for contrast, not the theme.
        p.text = contrast_text(bg);
    }
    if let Some(bg) = bg_set {
        let fg = p.text;
        p.bar_bg = bg;
        p.hover = mix(bg, fg, 5);
        p.pressed = mix(bg, fg, 3);
        p.active = mix(bg, fg, 8);
        p.bar_edge = mix(bg, fg, 10);
        p.face_edge = mix(bg, fg, 13);
        p.back_card = mix(bg, fg, 5);
        p.back_card_edge = mix(bg, fg, 13);
        p.indicator = mix(bg, fg, 50);
        p.menu_bg = mix(bg, fg, 3);
        p.menu_hover = mix(bg, fg, 20);
        p.menu_sel = mix(bg, fg, 15);
    }
    if fg_set.is_some() || bg_set.is_some() {
        p.menu_text = p.text;
        p.menu_text_dim = mix(p.menu_bg, p.text, 62);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(mode: ThemeMode) -> Theme {
        Theme { mode, ..Theme::default() }
    }

    #[test]
    fn mix_cases() {
        assert_eq!(mix(0x000000, 0xFFFFFF, 0), 0x000000);
        assert_eq!(mix(0x000000, 0xFFFFFF, 100), 0xFFFFFF);
        assert_eq!(mix(0x000000, 0xFFFFFF, 50), 0x808080);
        assert_eq!(mix(0x102030, 0x102030, 37), 0x102030);
        assert_eq!(mix(0xFF0000, 0x0000FF, 50), 0x800080);
        assert_eq!(mix(0x000000, 0xFFFFFF, 250), 0xFFFFFF);
    }

    #[test]
    fn dark_defaults() {
        let p = palette(&t(ThemeMode::Dark), false, None);
        assert!(p.dark);
        assert_eq!(p.opacity, 100);
        assert_eq!(p.accent, 0x22D3EE);
        assert_eq!(p.indicator_active, 0x22D3EE);
        assert_eq!(
            (p.bar_bg, p.bar_edge, p.text, p.hover, p.active),
            (0x1C1C1C, 0x2D2D2D, 0xFFFFFF, 0x242424, 0x282828)
        );
        assert_eq!(p.pressed, 0x202020);
        assert_eq!((p.face_edge, p.indicator, p.back_card, p.back_card_edge), (0x363636, 0x8E8E8E, 0x242424, 0x363636));
        assert_eq!(
            (p.menu_bg, p.menu_text, p.menu_text_dim, p.menu_hover, p.menu_sel),
            (0x202020, 0xFFFFFF, 0xA0A0A0, 0x404040, 0x383838)
        );
    }

    #[test]
    fn light_defaults() {
        let p = palette(&t(ThemeMode::Light), true, None);
        assert!(!p.dark);
        assert_eq!(
            (p.bar_bg, p.bar_edge, p.text, p.hover, p.active),
            (0xF0F0F0, 0xD5D5D5, 0x000000, 0xE3E3E3, 0xFFFFFF)
        );
        assert_eq!(p.pressed, 0xEAEAEA);
        assert_eq!((p.face_edge, p.indicator, p.back_card, p.back_card_edge), (0xD0D0D0, 0x707070, 0xE6E6E6, 0xC8C8C8));
        assert_eq!(
            (p.menu_bg, p.menu_text, p.menu_text_dim, p.menu_hover, p.menu_sel),
            (0xF3F3F3, 0x000000, 0x606060, 0xD0D0D0, 0xDCDCDC)
        );
    }

    #[test]
    fn system_mode_follows_system() {
        assert!(palette(&t(ThemeMode::System), true, None).dark);
        assert!(!palette(&t(ThemeMode::System), false, None).dark);
    }

    #[test]
    fn system_accent_only_when_source_system() {
        let mut th = t(ThemeMode::Dark);
        assert_eq!(palette(&th, true, Some(0x123456)).accent, 0x22D3EE);
        th.accent_source = AccentSource::System;
        assert_eq!(palette(&th, true, Some(0x123456)).accent, 0x123456);
        assert_eq!(palette(&th, true, None).accent, 0x22D3EE);
    }

    #[test]
    fn overrides_derive_via_mix() {
        let mut th = t(ThemeMode::Dark);
        th.background = Some("#102030".into());
        th.foreground = Some("#F0E0D0".into());
        let p = palette(&th, true, None);
        let (bg, fg) = (0x102030, 0xF0E0D0);
        assert_eq!(p.bar_bg, bg);
        assert_eq!(p.text, fg);
        assert_eq!(p.hover, mix(bg, fg, 5));
        assert_eq!(p.pressed, mix(bg, fg, 3));
        assert_eq!(p.active, mix(bg, fg, 8));
        assert_eq!(p.bar_edge, mix(bg, fg, 10));
        assert_eq!(p.face_edge, mix(bg, fg, 13));
        assert_eq!(p.back_card, mix(bg, fg, 5));
        assert_eq!(p.back_card_edge, mix(bg, fg, 13));
        assert_eq!(p.indicator, mix(bg, fg, 50));
        assert_eq!(p.menu_bg, mix(bg, fg, 3));
        assert_eq!(p.menu_hover, mix(bg, fg, 20));
        assert_eq!(p.menu_sel, mix(bg, fg, 15));
        assert_eq!(p.menu_text, fg);
        assert_eq!(p.menu_text_dim, mix(p.menu_bg, fg, 62));
    }

    #[test]
    fn light_background_in_light_mode_keeps_black_text() {
        let mut th = t(ThemeMode::Light);
        th.background = Some("FFFFFF".into());
        let p = palette(&th, false, None);
        assert_eq!(p.text, 0x000000);
        assert_eq!(p.hover, mix(0xFFFFFF, 0x000000, 5));
    }

    #[test]
    fn dark_background_in_light_mode_gets_white_text() {
        let mut th = t(ThemeMode::Light);
        th.background = Some("#203040".into());
        let p = palette(&th, false, None);
        let (bg, fg) = (0x203040, 0xFFFFFF);
        assert_eq!((p.text, p.menu_text), (fg, fg));
        assert_eq!(p.hover, mix(bg, fg, 5));
        assert_eq!(p.indicator, mix(bg, fg, 50));
        assert_eq!(p.menu_text_dim, mix(p.menu_bg, fg, 62));
    }

    #[test]
    fn light_background_in_dark_mode_gets_black_text() {
        let mut th = t(ThemeMode::Dark);
        th.background = Some("#E0E8F0".into());
        let p = palette(&th, true, None);
        assert_eq!((p.text, p.menu_text), (0x000000, 0x000000));
        assert_eq!(p.hover, mix(0xE0E8F0, 0, 5));
    }

    #[test]
    fn explicit_foreground_beats_contrast() {
        let mut th = t(ThemeMode::Light);
        th.background = Some("#203040".into());
        th.foreground = Some("#102030".into());
        let p = palette(&th, false, None);
        assert_eq!((p.text, p.menu_text), (0x102030, 0x102030));
    }

    #[test]
    fn contrast_ratio() {
        assert!((contrast(0x000000, 0xFFFFFF) - 21.0).abs() < 1e-9);
        assert!((contrast(0xFFFFFF, 0x000000) - 21.0).abs() < 1e-9);
        assert!((contrast(0x777777, 0x777777) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn contrast_threshold() {
        assert_eq!(contrast_text(0x000000), 0xFFFFFF);
        assert_eq!(contrast_text(0xFFFFFF), 0x000000);
        assert_eq!(contrast_text(0x808080), 0x000000);
        assert_eq!(contrast_text(0x595959), 0xFFFFFF);
    }
}
