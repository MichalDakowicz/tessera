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
#[path = "popover_colours_tests.rs"]
mod tests;
