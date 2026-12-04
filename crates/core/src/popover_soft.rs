//! The Soft popover style: roomy and round, with 12 px item fills, a pill search box, no bands or
//! divider lines and bigger tiles. The outer corner stays at the 8 px DWM rounds to, so DWM keeps
//! drawing the shadow and the outline. Text and scroll thumb colours are the Windows ones.

use crate::popover::{PopoverDef, PopoverFlags, PopoverMetrics, PopoverTokens};
use crate::popover_windows::WINDOWS;

pub const SOFT: PopoverDef = PopoverDef {
    metrics: PopoverMetrics {
        radius: 8,
        item_radius: 12,
        item_pad: 4,
        gap: 16,
        flyout_pad: 8,
        flyout_min_w: 256,
        flyout_max_w: 376,
        // Five tile columns with a few DIPs of slack, so pixel rounding never drops one.
        start_w: 608,
        start_h: 720,
        band_h: 80,
        footer_h: 72,
        content_x: 32,
        field_h: 44,
        field_radius: 22,
        field_x: 32,
        field_glyph: 18,
        field_text_x: 48,
        header_text: 15,
        header_x: 66,
        header_top: 24,
        header_gap: 18,
        section_gap: 28,
        tile_w: 108,
        tile_h: 100,
        tile_icon: 40,
        tile_icon_top: 14,
        tile_label_gap: 8,
        row_h: 60,
        row_icon: 36,
        col_pitch: 272,
        list_row: 44,
        list_icon: 24,
        list_text_x: 52,
        cell: 40,
        cell_icon: 16,
        foot_pad: 54,
        foot_btn: 44,
        foot_gap: 8,
        avatar: 32,
        user_pad: 12,
        glyph: 16,
        chevron: 8,
        body_text: 14,
        caption_text: 12,
        focus_outer: 2,
        focus_inner: 1,
        sel_pill_w: 3,
        sel_pill_h: 16,
        thumb_w: 4,
        thumb_inset: 4,
    },
    dark: PopoverTokens {
        surface: 0xFF2A2A2E,
        // No bands and no divider: alpha 0 resolves to the surface (or to no line at all).
        band: 0x00000000,
        flyout: 0xFF2A2A2E,
        divider: 0x00000000,
        border: 0x14FFFFFF,
        card: 0xFF2A2A2E,
        card_edge: 0x00000000,
        hover: 0x18FFFFFF,
        pressed: 0x10FFFFFF,
        field: 0x14FFFFFF,
        field_edge: 0x00000000,
        ..WINDOWS.dark
    },
    light: PopoverTokens {
        surface: 0xFFFAFAFC,
        band: 0x00000000,
        flyout: 0xFFFAFAFC,
        divider: 0x00000000,
        border: 0x14000000,
        card: 0xFFFAFAFC,
        card_edge: 0x00000000,
        hover: 0x0F000000,
        pressed: 0x0A000000,
        field: 0x0D000000,
        field_edge: 0x00000000,
        ..WINDOWS.light
    },
    // DWM rounds at 8 px and draws the outline and shadow, as for Windows.
    flags: PopoverFlags { bands: false, ..WINDOWS.flags },
};

#[cfg(test)]
#[path = "popover_soft_tests.rs"]
mod tests;
