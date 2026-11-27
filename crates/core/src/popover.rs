use crate::{mix, palette, Theme};
use serde::{Deserialize, Deserializer, Serialize};
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PopoverStyle {
    #[default]
    Windows,
}
pub fn lenient<'de, D: Deserializer<'de>>(d: D) -> Result<PopoverStyle, D::Error> {
    let _ = String::deserialize(d)?;
    Ok(PopoverStyle::Windows)
}
pub type Token = u32;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopoverTokens {
    pub surface: Token, // Start body
    pub band: Token,    // Start search band and footer
    pub flyout: Token,  // group, overflow, tray, menus
    pub divider: Token,
    pub border: Token, // DWM border
    pub card: Token,
    pub card_edge: Token,
    pub text: Token,
    pub text_secondary: Token,
    pub text_tertiary: Token,
    pub text_disabled: Token,
    pub hover: Token,
    pub pressed: Token,
    pub field: Token,
    pub field_edge: Token,
    pub scroll_thumb: Token,
}

/// Sizes in DIPs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopoverMetrics {
    pub radius: u16,
    pub item_radius: u16,
    pub gap: u16,
    pub flyout_pad: u16,
    pub start_w: u16,
    pub start_h: u16,
    pub band_h: u16,
    pub footer_h: u16,
    pub content_x: u16,
    pub field_h: u16,
    pub field_x: u16,
    pub field_glyph: u16,
    pub field_text_x: u16,
    pub header_text: u16,
    pub header_x: u16,
    pub header_top: u16,
    pub header_gap: u16,
    pub section_gap: u16,
    pub tile_w: u16,
    pub tile_h: u16,
    pub tile_icon: u16,
    pub tile_icon_top: u16,
    pub tile_label_gap: u16,
    pub row_h: u16,
    pub row_icon: u16,
    pub col_pitch: u16,
    pub list_row: u16,
    pub list_icon: u16,
    pub list_text_x: u16,
    pub cell: u16,
    pub cell_icon: u16,
    pub foot_pad: u16,
    pub foot_btn: u16,
    pub foot_gap: u16,
    pub avatar: u16,
    pub glyph: u16,
    pub body_text: u16,
    pub caption_text: u16,
    pub focus_outer: u16,
    pub focus_inner: u16,
    pub sel_pill_w: u16,
    pub sel_pill_h: u16,
    pub thumb_w: u16,
    pub thumb_inset: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Centre {
    WorkArea,
    Anchor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopoverFlags {
    pub dwm_round: bool,
    pub dwm_shadow: bool,
    pub bands: bool,          // tint the Start search band and footer
    pub start_centre: Centre, // Start with a centred bar
    pub flyout_centre: Centre,
    pub anim: bool,
}

pub struct PopoverDef {
    pub metrics: PopoverMetrics,
    pub dark: PopoverTokens,
    pub light: PopoverTokens,
    pub flags: PopoverFlags,
}

pub const WINDOWS: PopoverDef = PopoverDef {
    metrics: PopoverMetrics {
        radius: 8,
        item_radius: 4,
        gap: 12,
        flyout_pad: 4,
        start_w: 642,
        start_h: 726,
        band_h: 64,
        footer_h: 64,
        content_x: 32,
        field_h: 32,
        field_x: 32,
        field_glyph: 16,
        field_text_x: 44,
        header_text: 14,
        header_x: 64,
        header_top: 34,
        header_gap: 20,
        section_gap: 32,
        tile_w: 96,
        tile_h: 84,
        tile_icon: 32,
        tile_icon_top: 12,
        tile_label_gap: 8,
        row_h: 56,
        row_icon: 32,
        col_pitch: 288,
        list_row: 40,
        list_icon: 24,
        list_text_x: 48,
        cell: 40,
        cell_icon: 16,
        foot_pad: 52,
        foot_btn: 40,
        foot_gap: 4,
        avatar: 32,
        glyph: 16,
        body_text: 14,
        caption_text: 12,
        focus_outer: 2,
        focus_inner: 1,
        sel_pill_w: 3,
        sel_pill_h: 16,
        thumb_w: 2,
        thumb_inset: 4,
    },
    dark: PopoverTokens {
        surface: 0xFF242424,
        band: 0xFF1C1C1C,
        flyout: 0xFF2C2C2C,
        divider: 0x19000000,
        border: 0xFF2F2F2F,
        card: 0xFF2C2C2C,
        card_edge: 0xFF202020,
        text: 0xFFFFFFFF,
        text_secondary: 0xC5FFFFFF,
        text_tertiary: 0x87FFFFFF,
        text_disabled: 0x5DFFFFFF,
        hover: 0x0FFFFFFF,
        pressed: 0x0AFFFFFF,
        field: 0xB31E1E1E,
        field_edge: 0x12FFFFFF,
        scroll_thumb: 0x8BFFFFFF,
    },
    light: PopoverTokens {
        surface: 0xFFF3F3F3,
        band: 0xFFEEEEEE,
        flyout: 0xFFF9F9F9,
        divider: 0x0F000000,
        border: 0xFFE5E5E5,
        card: 0xFFFFFFFF,
        card_edge: 0xFFE5E5E5,
        text: 0xE4000000,
        text_secondary: 0x9E000000,
        text_tertiary: 0x72000000,
        text_disabled: 0x5C000000,
        hover: 0x09000000,
        pressed: 0x06000000,
        field: 0xB3FFFFFF,
        field_edge: 0x12000000,
        scroll_thumb: 0x72000000,
    },
    flags: PopoverFlags {
        dwm_round: true,
        dwm_shadow: true,
        bands: true,
        start_centre: Centre::WorkArea,
        flyout_centre: Centre::Anchor,
        anim: true,
    },
};
pub fn def(style: PopoverStyle) -> &'static PopoverDef {
    match style {
        PopoverStyle::Windows => &WINDOWS,
    }
}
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
    pub field: u32,
    pub field_edge: u32,
    pub field_text_tertiary: u32,
    pub scroll_thumb: u32,
    pub accent: u32,
    pub focus_outer: u32,
}

pub fn over(token: Token, bg: u32) -> u32 {
    let a = token >> 24;
    let ch = |n: u32| ((((token >> n) & 255) * a + ((bg >> n) & 255) * (255 - a) + 127) / 255) << n;
    ch(16) | ch(8) | ch(0)
}
pub fn popover_palette(theme: &Theme, dark: bool, accent: u32) -> PopoverPalette {
    let d = def(theme.popover_style);
    let t = if dark { d.dark } else { d.light };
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
        field,
        field_edge: over(t.field_edge, field),
        field_text_tertiary: over(t.text_tertiary, field),
        scroll_thumb: over(t.scroll_thumb, surface),
        accent: accent & 0xffffff,
        focus_outer: over(t.text, surface),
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
        p.field = p.surface;
        p.field_edge = old.face_edge;
        p.field_text_tertiary = p.text_tertiary;
        p.divider = old.face_edge;
        p.border = old.face_edge;
        p.card = p.surface;
        p.card_edge = old.face_edge;
        p.scroll_thumb = p.text_secondary;
        p.focus_outer = p.text;
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;
    #[test]
    fn schema_compatibility() {
        let c = Config::from_json(r##"{"theme":{"mode":"dark","accent":"#112233"}}"##).unwrap();
        assert_eq!(c.theme.popover_style, PopoverStyle::Windows);
        assert!(c.start.show_account && WINDOWS.flags.anim);
        let json = c.to_json().unwrap();
        assert!(json.contains("\"popover_style\": \"windows\""));
        assert_eq!(Config::from_json(&json).unwrap(), c);
        let c = Config::from_json(r##"{"theme":{"popover_style":"glass","accent":"#123456"}}"##).unwrap();
        assert_eq!(c.theme.popover_style, PopoverStyle::Windows);
        assert_eq!(c.theme.accent, "#123456");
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
}
