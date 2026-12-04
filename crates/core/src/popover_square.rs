//! The Square popover style: square corners, one flat surface and a hairline outline, with the
//! Windows gap, shadow and open animation. Text and scroll thumb colours are the Windows ones.

use crate::popover::{PopoverDef, PopoverFlags, PopoverMetrics, PopoverTokens};
use crate::popover_windows::WINDOWS;

pub const SQUARE: PopoverDef = PopoverDef {
    metrics: PopoverMetrics {
        radius: 0,
        item_radius: 0,
        item_pad: 4,
        gap: 12,
        flyout_pad: 1,
        flyout_min_w: 240,
        flyout_max_w: 360,
        start_w: 626,
        start_h: 726,
        band_h: 48,
        footer_h: 48,
        content_x: 24,
        // The search box is the whole band: a tinted strip over its divider.
        field_h: 48,
        field_radius: 0,
        field_x: 0,
        field_glyph: 16,
        field_text_x: 44,
        header_text: 14,
        header_x: 56,
        header_top: 24,
        header_gap: 16,
        section_gap: 24,
        tile_w: 96,
        tile_h: 84,
        tile_icon: 32,
        tile_icon_top: 12,
        tile_label_gap: 8,
        row_h: 56,
        row_icon: 32,
        col_pitch: 289,
        list_row: 36,
        list_icon: 20,
        list_text_x: 40,
        cell: 40,
        cell_icon: 16,
        foot_pad: 44,
        foot_btn: 40,
        foot_gap: 0,
        avatar: 28,
        user_pad: 12,
        glyph: 16,
        chevron: 8,
        body_text: 14,
        caption_text: 12,
        focus_outer: 2,
        focus_inner: 1,
        // A full-height accent bar on the selected result.
        sel_pill_w: 3,
        sel_pill_h: 56,
        thumb_w: 2,
        thumb_inset: 0,
    },
    dark: PopoverTokens {
        surface: 0xFF1F1F1F,
        band: 0x00000000,
        flyout: 0xFF1F1F1F,
        divider: 0x24FFFFFF,
        border: 0x40FFFFFF,
        card: 0xFF1F1F1F,
        card_edge: 0x24FFFFFF,
        hover: 0x17FFFFFF,
        pressed: 0x10FFFFFF,
        field: 0x0AFFFFFF,
        field_edge: 0x00000000,
        ..WINDOWS.dark
    },
    light: PopoverTokens {
        surface: 0xFFF5F5F5,
        band: 0x00000000,
        flyout: 0xFFF5F5F5,
        divider: 0x24000000,
        border: 0x40000000,
        card: 0xFFF5F5F5,
        card_edge: 0x24000000,
        hover: 0x14000000,
        pressed: 0x0F000000,
        field: 0x0A000000,
        field_edge: 0x00000000,
        ..WINDOWS.light
    },
    flags: PopoverFlags { dwm_round: false, bands: false, ..WINDOWS.flags },
};

#[cfg(test)]
#[path = "popover_square_tests.rs"]
mod tests;
