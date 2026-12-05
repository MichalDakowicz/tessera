use super::*;
use crate::{contrast, def, popover_palette, PopoverStyle, Theme};

/// Every style with its own table.
const BUILT: [PopoverStyle; 4] =
    [PopoverStyle::Windows, PopoverStyle::Compact, PopoverStyle::Square, PopoverStyle::Soft];

#[test]
fn compact_matches_the_design_table() {
    let m = COMPACT.metrics;
    assert_eq!((m.radius, m.item_radius, m.gap, m.flyout_pad), (8, 4, 8, 2));
    assert_eq!((m.field_radius, m.item_pad, m.user_pad), (14, 4, 8));
    assert_eq!((m.flyout_min_w, m.flyout_max_w, m.start_w, m.start_h), (200, 320, 516, 560));
    assert_eq!((m.band_h, m.footer_h, m.content_x), (48, 48, 16));
    assert_eq!((m.field_h, m.field_x, m.field_glyph, m.field_text_x), (28, 16, 10, 34));
    assert_eq!((m.header_text, m.header_x, m.header_top, m.header_gap, m.section_gap), (12, 44, 20, 12, 16));
    assert_eq!((m.tile_w, m.tile_h, m.tile_icon, m.tile_icon_top, m.tile_label_gap), (80, 68, 24, 8, 4));
    assert_eq!((m.row_h, m.row_icon, m.col_pitch), (40, 24, 242));
    assert_eq!((m.list_row, m.list_icon, m.list_text_x, m.cell, m.cell_icon), (30, 16, 32, 32, 16));
    assert_eq!((m.foot_pad, m.foot_btn, m.foot_gap), (36, 32, 2));
    assert_eq!((m.avatar, m.glyph, m.chevron, m.body_text, m.caption_text), (24, 14, 8, 13, 11));
    assert_eq!((m.focus_outer, m.focus_inner, m.sel_pill_w, m.sel_pill_h), (2, 1, 3, 12));
    assert_eq!((m.thumb_w, m.thumb_inset), (2, 3));
    assert_eq!((COMPACT.dark, COMPACT.light, COMPACT.flags), (WINDOWS.dark, WINDOWS.light, WINDOWS.flags));
    assert!(def(&PopoverStyle::Compact) == &COMPACT && def(&PopoverStyle::Windows) == &WINDOWS);
}

#[test]
fn every_built_style_fits_its_own_boxes() {
    for style in BUILT {
        let m = def(&style).metrics;
        assert_eq!(m.header_x, m.content_x + (m.tile_w - m.tile_icon) / 2, "{style:?}");
        assert_eq!(m.foot_pad + m.user_pad, m.header_x, "{style:?}");
        // GDI Segoe UI at 96 DPI: 12 px Windows = 30 px; 11 px Compact = 26 px.
        let two_lines = match style {
            PopoverStyle::Windows | PopoverStyle::Square | PopoverStyle::Soft => 30,
            PopoverStyle::Compact => 26,
            _ => unreachable!(),
        };
        assert!(m.tile_icon_top + m.tile_icon + m.tile_label_gap + two_lines <= m.tile_h, "{style:?}");
        assert!(m.row_h >= m.row_icon.max(two_lines), "{style:?}");
        assert!(2 * m.col_pitch <= m.start_w - 2 * m.content_x, "{style:?}");
    }
}

#[test]
fn compact_label_fits_at_scaled_dpi() {
    let m = COMPACT.metrics;
    // GDI CreateFontW, Segoe UI fallback, normal weight, character heights 14 px
    // at 120 DPI (125%) and 17 px at 144 DPI (150%); GetTextMetricsW gives
    // 19 and 23 px per line, respectively.
    for (percent, two_lines, expected_available) in [(125, 38, 40), (150, 46, 48)] {
        let scale = |value: u16| (u32::from(value) * percent + 50) / 100;
        let available = scale(m.tile_h) - scale(m.tile_icon_top) - scale(m.tile_icon) - scale(m.tile_label_gap);
        assert_eq!(available, expected_available);
        assert!(two_lines <= available);
        assert!(two_lines <= scale(m.row_h));
    }
    // Known Windows style gap at 150%: two lines need 50 px, but the tile has 48 px.
}

#[test]
fn every_built_style_keeps_text_readable() {
    for popover_style in BUILT {
        let theme = Theme { popover_style, ..Theme::default() };
        for dark in [true, false] {
            let p = popover_palette(&theme, dark, 0x22D3EE);
            for bg in [p.surface, p.flyout, p.hover, p.flyout_hover] {
                for text in [p.text, p.text_secondary] {
                    assert!(contrast(text, bg) >= 4.5, "{:?} dark {dark}: {text:06X} on {bg:06X}", theme.popover_style);
                }
            }
        }
    }
}
