use super::*;
use crate::{contrast, def, popover_palette, PopoverStyle, Theme};

#[test]
fn square_matches_the_design_table() {
    let m = SQUARE.metrics;
    assert_eq!((m.radius, m.item_radius, m.gap, m.flyout_pad), (0, 0, 12, 1));
    assert_eq!((m.field_radius, m.item_pad, m.user_pad), (0, 4, 12));
    assert_eq!((m.flyout_min_w, m.flyout_max_w, m.start_w, m.start_h), (240, 360, 626, 726));
    assert_eq!((m.band_h, m.footer_h, m.content_x), (48, 48, 24));
    assert_eq!((m.field_h, m.field_x, m.field_glyph, m.field_text_x), (48, 0, 16, 44));
    assert_eq!((m.header_text, m.header_x, m.header_top, m.header_gap, m.section_gap), (14, 56, 24, 16, 24));
    assert_eq!((m.tile_w, m.tile_h, m.tile_icon, m.tile_icon_top, m.tile_label_gap), (96, 84, 32, 12, 8));
    assert_eq!((m.row_h, m.row_icon, m.col_pitch), (56, 32, 289));
    assert_eq!((m.list_row, m.list_icon, m.list_text_x, m.cell, m.cell_icon), (36, 20, 40, 40, 16));
    assert_eq!((m.foot_pad, m.foot_btn, m.foot_gap), (44, 40, 0));
    assert_eq!((m.avatar, m.glyph, m.chevron, m.body_text, m.caption_text), (28, 16, 8, 14, 12));
    assert_eq!((m.focus_outer, m.focus_inner, m.sel_pill_w, m.sel_pill_h), (2, 1, 3, 56));
    assert_eq!((m.thumb_w, m.thumb_inset), (2, 0));
    let f = SQUARE.flags;
    assert_eq!((f.dwm_round, f.dwm_shadow, f.bands, f.anim), (false, true, false, true));
    assert_eq!((f.start_centre, f.flyout_centre), (WINDOWS.flags.start_centre, WINDOWS.flags.flyout_centre));
    assert!(def(&PopoverStyle::Square) == &SQUARE);
}

#[test]
fn square_resolves_to_the_design_colours() {
    let theme = Theme { popover_style: PopoverStyle::Square, ..Theme::default() };
    for (dark, surface, divider, border, hover, field) in [
        (true, 0x1F1F1F, 0x3F3F3F, 0x575757, 0x333333, 0x282828),
        (false, 0xF5F5F5, 0xD2D2D2, 0xB8B8B8, 0xE2E2E2, 0xEBEBEB),
    ] {
        let p = popover_palette(&theme, dark, 0x22D3EE);
        // One flat surface: the bands and flyouts are the body.
        assert_eq!([p.surface, p.band, p.flyout], [surface; 3], "dark {dark}");
        assert_eq!([p.divider, p.border, p.hover, p.field], [divider, border, hover, field], "dark {dark}");
        assert_eq!(p.field_edge, p.field);
        for bg in [p.surface, p.flyout, p.hover] {
            for text in [p.text, p.text_secondary] {
                assert!(contrast(text, bg) >= 5.0, "dark {dark}: {text:06X} on {bg:06X}");
            }
        }
    }
    // Text and thumb tokens are the Windows ones.
    for (square, windows) in [(SQUARE.dark, WINDOWS.dark), (SQUARE.light, WINDOWS.light)] {
        let text = |t: PopoverTokens| [t.text, t.text_secondary, t.text_tertiary, t.text_disabled, t.scroll_thumb];
        assert_eq!(text(square), text(windows));
    }
}

#[test]
fn square_with_a_custom_background_outlines_the_search_box() {
    let theme = Theme { popover_style: PopoverStyle::Square, background: Some("#102030".into()), ..Theme::default() };
    let p = popover_palette(&theme, true, 1);
    assert_eq!((p.band, p.field), (p.surface, p.surface));
    assert_ne!(p.field_edge, p.surface);
}

#[test]
fn square_labels_fit_at_scaled_dpi() {
    let m = SQUARE.metrics;
    // GDI Segoe UI two caption lines: 30 px at 100 %, 38 px at 125 %, 50 px at 150 %. The tile
    // is the Windows one, so at 150 % it keeps the Windows style's 48 px: the label then ends
    // in an ellipsis on its first line.
    for (percent, two_lines, available) in [(100, 30, 32), (125, 38, 40), (150, 50, 48)] {
        let scale = |value: u16| (u32::from(value) * percent + 50) / 100;
        let room = scale(m.tile_h) - scale(m.tile_icon_top) - scale(m.tile_icon) - scale(m.tile_label_gap);
        assert_eq!(room, available, "{percent}");
        assert_eq!(two_lines <= room, percent < 150, "{percent}");
        assert!(two_lines <= scale(m.row_h), "{percent}");
        // One body line (19 / 24 / 29 px) in an All list row, and its icon.
        assert!(scale(14) * 4 / 3 < scale(m.list_row), "{percent}");
        assert!(scale(m.list_icon) <= scale(m.list_row), "{percent}");
    }
    let w = WINDOWS.metrics;
    let tile = |m: PopoverMetrics| (m.tile_w, m.tile_h, m.tile_icon, m.tile_icon_top, m.tile_label_gap, m.item_pad);
    assert_eq!(tile(m), tile(w));
}
