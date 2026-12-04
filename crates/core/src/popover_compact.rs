//! The Compact popover style: Windows colours and flags, about a fifth smaller.

use crate::popover::{PopoverDef, PopoverMetrics};
use crate::popover_windows::WINDOWS;

pub const COMPACT: PopoverDef = PopoverDef {
    metrics: PopoverMetrics {
        radius: 8,
        item_radius: 4,
        gap: 8,
        flyout_pad: 2,
        flyout_min_w: 200,
        flyout_max_w: 320,
        start_w: 516,
        start_h: 560,
        band_h: 48,
        footer_h: 48,
        content_x: 16,
        field_h: 28,
        field_x: 16,
        field_glyph: 10,
        field_text_x: 34,
        header_text: 12,
        header_x: 44,
        header_top: 20,
        header_gap: 12,
        section_gap: 16,
        tile_w: 80,
        tile_h: 68,
        tile_icon: 24,
        tile_icon_top: 8,
        tile_label_gap: 4,
        row_h: 40,
        row_icon: 24,
        col_pitch: 242,
        list_row: 30,
        list_icon: 16,
        list_text_x: 32,
        cell: 32,
        cell_icon: 16,
        foot_pad: 36,
        foot_btn: 32,
        foot_gap: 2,
        avatar: 24,
        glyph: 14,
        chevron: 8,
        body_text: 13,
        caption_text: 11,
        focus_outer: 2,
        focus_inner: 1,
        sel_pill_w: 3,
        sel_pill_h: 12,
        thumb_w: 2,
        thumb_inset: 3,
    },
    dark: WINDOWS.dark,
    light: WINDOWS.light,
    flags: WINDOWS.flags,
};

#[cfg(test)]
#[path = "popover_compact_tests.rs"]
mod tests;
