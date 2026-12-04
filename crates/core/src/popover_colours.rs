//! Popover colours: a style's tokens resolved to opaque colours for one theme, mode and accent.

use crate::popover::{def, PopoverTokens, Token};
use crate::{contrast, mix, palette, Theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopoverPalette {
    pub surface: u32,
    pub band: u32,
    pub flyout: u32,
    pub divider: u32,
    pub border: u32,
    pub card: u32,
    pub card_edge: u32,
    pub text: u32,
    pub text_secondary: u32,
    pub text_tertiary: u32,
    pub text_disabled: u32,
    pub hover: u32,
    pub pressed: u32, // over `surface`
    pub flyout_hover: u32,
    pub flyout_pressed: u32, // over `flyout`
    pub band_hover: u32,     // footer buttons, over `band`
    pub band_pressed: u32,
    pub field: u32,
    pub field_edge: u32,
    pub field_text_tertiary: u32,
    pub scroll_thumb: u32,
    pub accent: u32,
    /// The accent shade for marks on a `hover` fill (the selected row's pill): the accent, or
    /// darker (lighter on a dark fill) until it reaches `MARK_CONTRAST` against that fill.
    pub accent_mark: u32,
    pub focus_outer: u32,
    /// 0xAARRGGBB: the band dividers on the alpha path, text at `GLASS_DIVIDER_A`, so they
    /// read over whatever shows through the glass.
    pub divider_glass: u32,
    /// The account initials circle when there is no account picture: the footer band mixed
    /// `AVATAR_MIX` % towards the text, so the initials in `text` keep their contrast.
    pub avatar: u32,
}

/// WCAG minimum for graphical objects (1.4.11).
pub const MARK_CONTRAST: f64 = 3.0;
/// Alpha of the text colour the dividers take on the alpha path.
pub const GLASS_DIVIDER_A: u32 = 0x33;
/// How far the initials circle sits from the band towards the text, in percent.
pub const AVATAR_MIX: u8 = 20;

/// `accent`, mixed towards black on a light `fill` (white on a dark one) in 5 % steps until it
/// has `min` contrast against `fill`. Windows picks its accent shades by contrast the same way.
pub fn accent_on(accent: u32, fill: u32, min: f64) -> u32 {
    let toward = if contrast(fill, 0) > contrast(fill, 0xFFFFFF) { 0 } else { 0xFFFFFF };
    (0..=20u8).map(|i| mix(accent, toward, i * 5)).find(|&c| contrast(c, fill) >= min).unwrap_or(toward)
}

pub fn over(token: Token, bg: u32) -> u32 {
    let a = token >> 24;
    let ch = |n: u32| ((((token >> n) & 255) * a + ((bg >> n) & 255) * (255 - a) + 127) / 255) << n;
    ch(16) | ch(8) | ch(0)
}
pub fn popover_palette(theme: &Theme, dark: bool, accent: u32) -> PopoverPalette {
    let d = def(&theme.popover_style);
    resolve(if dark { d.dark } else { d.light }, theme, dark, accent)
}

fn resolve(t: PopoverTokens, theme: &Theme, dark: bool, accent: u32) -> PopoverPalette {
    // A style whose divider is fully transparent draws no lines, on any path or override.
    let lines = t.divider >> 24 != 0;
    let base = if dark { 0 } else { 0xffffff };
    let surface = over(t.surface, base);
    let band = over(t.band, surface);
    let flyout = over(t.flyout, surface);
    let field = over(t.field, band);
    let mut p = PopoverPalette {
        surface,
        band,
        flyout,
        divider: over(t.divider, band),
        border: over(t.border, surface),
        card: over(t.card, surface),
        card_edge: over(t.card_edge, surface),
        text: over(t.text, surface),
        text_secondary: over(t.text_secondary, surface),
        text_tertiary: over(t.text_tertiary, surface),
        text_disabled: over(t.text_disabled, surface),
        hover: over(t.hover, surface),
        pressed: over(t.pressed, surface),
        flyout_hover: over(t.hover, flyout),
        flyout_pressed: over(t.pressed, flyout),
        band_hover: over(t.hover, band),
        band_pressed: over(t.pressed, band),
        field,
        field_edge: over(t.field_edge, field),
        field_text_tertiary: over(t.text_tertiary, field),
        scroll_thumb: over(t.scroll_thumb, surface),
        accent: accent & 0xffffff,
        accent_mark: 0,
        focus_outer: over(t.text, surface),
        divider_glass: 0,
        avatar: 0,
    };
    if theme.background.is_some() || theme.foreground.is_some() {
        let old = palette(theme, dark, Some(accent));
        p.surface = old.menu_bg;
        p.band = old.menu_bg;
        p.flyout = old.menu_bg;
        p.text = old.menu_text;
        p.text_secondary = old.menu_text_dim;
        p.text_tertiary = old.menu_text_dim;
        p.text_disabled = mix(p.surface, p.text, 36);
        p.hover = old.menu_hover;
        p.pressed = old.menu_sel;
        p.flyout_hover = p.hover;
        p.flyout_pressed = p.pressed;
        p.band_hover = p.hover;
        p.band_pressed = p.pressed;
        p.field = p.surface;
        p.field_edge = old.face_edge;
        p.field_text_tertiary = p.text_tertiary;
        p.divider = if lines { old.face_edge } else { p.surface };
        p.border = old.face_edge;
        p.card = p.surface;
        p.card_edge = old.face_edge;
        p.scroll_thumb = p.text_secondary;
        p.focus_outer = p.text;
    }
    p.accent_mark = accent_on(p.accent, p.hover, MARK_CONTRAST);
    p.divider_glass = if lines { (GLASS_DIVIDER_A << 24) | p.text } else { 0 };
    p.avatar = mix(p.band, p.text, AVATAR_MIX);
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WINDOWS;
    #[test]
    fn windows_palette_is_unchanged() {
        let rows = [
            (true, [0x242424, 0x1C1C1C, 0x2C2C2C, 0x191919, 0x2F2F2F, 0x313131, 0x1D1D1D]),
            (false, [0xF3F3F3, 0xEEEEEE, 0xF9F9F9, 0xE0E0E0, 0xE5E5E5, 0xEAEAEA, 0xFAFAFA]),
        ];
        for (dark, want) in rows {
            let p = popover_palette(&Theme::default(), dark, 0x22D3EE);
            assert_eq!([p.surface, p.band, p.flyout, p.divider, p.border, p.hover, p.field], want, "dark {dark}");
        }
    }
    #[test]
    fn a_transparent_divider_draws_no_lines() {
        let plain = Theme::default();
        let custom = Theme { background: Some("#102030".into()), ..Theme::default() };
        for (dark, tokens) in [(true, WINDOWS.dark), (false, WINDOWS.light)] {
            let none = PopoverTokens { divider: 0, ..tokens };
            let p = resolve(none, &plain, dark, 1);
            assert_eq!((p.divider, p.divider_glass), (p.band, 0), "dark {dark}");
            let p = resolve(none, &custom, dark, 1);
            assert_eq!((p.divider, p.divider_glass), (p.surface, 0), "dark {dark}");
            assert_ne!(p.border, p.surface);
            let p = resolve(tokens, &custom, dark, 1);
            assert_ne!(p.divider, p.surface);
            assert_ne!(p.divider_glass, 0);
        }
    }
    #[test]
    fn blending_and_modes() {
        assert_eq!(over(0xC5FFFFFF, 0x242424), 0xCDCDCD);
        assert_eq!(over(0x87FFFFFF, 0x1D1D1D), 0x959595);
        assert_eq!(over(0x19000000, 0x1C1C1C), 0x191919);
        let t = Theme::default();
        assert_eq!(popover_palette(&t, true, 1).surface, 0x242424);
        assert_eq!(popover_palette(&t, false, 1).surface, 0xF3F3F3);
        let t = Theme { background: Some("#102030".into()), foreground: Some("#F0E0D0".into()), ..t };
        assert_eq!(popover_palette(&t, true, 1).surface, mix(0x102030, 0xF0E0D0, 3));
    }
    #[test]
    fn accent_mark_keeps_contrast_on_the_hover_fill() {
        // Enough contrast already: unchanged, in either mode.
        assert_eq!(accent_on(0x22D3EE, 0x313131, MARK_CONTRAST), 0x22D3EE);
        assert_eq!(accent_on(0x005FB8, 0xEAEAEA, MARK_CONTRAST), 0x005FB8);
        // Cyan on the light hover fill darkens, only as far as needed.
        let c = accent_on(0x22D3EE, 0xEAEAEA, MARK_CONTRAST);
        assert!(contrast(c, 0xEAEAEA) >= MARK_CONTRAST);
        let step = (1..=20u8).find(|&i| mix(0x22D3EE, 0, i * 5) == c).unwrap();
        assert!(contrast(mix(0x22D3EE, 0, (step - 1) * 5), 0xEAEAEA) < MARK_CONTRAST);
        // A dark accent on a dark fill lightens.
        let c = accent_on(0x101860, 0x313131, MARK_CONTRAST);
        assert!(contrast(c, 0x313131) >= MARK_CONTRAST);
        assert!(luminance_order(c, 0x101860));
        // Unreachable minimum: the end of the ramp.
        assert_eq!(accent_on(0x808080, 0x808080, 30.0), 0x000000);
        let t = Theme { mode: crate::ThemeMode::Light, ..Theme::default() };
        let p = popover_palette(&t, false, 0x22D3EE);
        assert_eq!(p.hover, 0xEAEAEA);
        assert!(contrast(p.accent_mark, p.hover) >= MARK_CONTRAST);
        assert_eq!(popover_palette(&t, true, 0x22D3EE).accent_mark, 0x22D3EE);
    }
    fn luminance_order(lighter: u32, darker: u32) -> bool {
        contrast(lighter, 0) > contrast(darker, 0)
    }
    #[test]
    fn avatar_sits_between_band_and_text_and_keeps_the_initials_readable() {
        let t = Theme::default();
        for dark in [true, false] {
            let p = popover_palette(&t, dark, 1);
            assert_eq!(p.avatar, mix(p.band, p.text, AVATAR_MIX));
            assert_ne!(p.avatar, p.band);
            assert!(contrast(p.text, p.avatar) >= 4.5, "dark {dark}");
        }
    }
    #[test]
    fn glass_divider_is_text_at_low_alpha() {
        let t = Theme::default();
        assert_eq!(popover_palette(&t, true, 1).divider_glass, 0x33FFFFFF);
        let light = popover_palette(&t, false, 1);
        assert_eq!(light.divider_glass, 0x3300_0000 | light.text);
    }
}
