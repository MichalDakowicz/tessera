use super::*;
use crate::{contrast, def, popover_palette, PopoverStyle, Theme, COMPACT, SQUARE};

#[test]
fn soft_matches_the_design_table() {
    let m = SOFT.metrics;
    assert_eq!((m.radius, m.item_radius, m.gap, m.flyout_pad), (8, 12, 16, 8));
    assert_eq!((m.field_radius, m.item_pad, m.user_pad), (22, 4, 12));
    assert_eq!((m.flyout_min_w, m.flyout_max_w, m.start_w, m.start_h), (256, 376, 608, 720));
    assert_eq!((m.band_h, m.footer_h, m.content_x), (80, 72, 32));
    assert_eq!((m.field_h, m.field_x, m.field_glyph, m.field_text_x), (44, 32, 18, 48));
    assert_eq!((m.header_text, m.header_x, m.header_top, m.header_gap, m.section_gap), (15, 66, 24, 18, 28));
    assert_eq!((m.tile_w, m.tile_h, m.tile_icon, m.tile_icon_top, m.tile_label_gap), (108, 100, 40, 14, 8));
    assert_eq!((m.row_h, m.row_icon, m.col_pitch), (60, 36, 272));
    assert_eq!((m.list_row, m.list_icon, m.list_text_x, m.cell, m.cell_icon), (44, 24, 52, 40, 16));
    assert_eq!((m.foot_pad, m.foot_btn, m.foot_gap), (54, 44, 8));
    assert_eq!((m.avatar, m.glyph, m.chevron, m.body_text, m.caption_text), (32, 16, 8, 14, 12));
    assert_eq!((m.focus_outer, m.focus_inner, m.sel_pill_w, m.sel_pill_h), (2, 1, 3, 16));
    assert_eq!((m.thumb_w, m.thumb_inset), (4, 4));
    // DWM rounds the 8 px outer corner and keeps the shadow, outline and animation.
    let f = SOFT.flags;
    assert_eq!((f.dwm_round, f.dwm_shadow, f.bands, f.anim), (true, true, false, true));
    assert_eq!((f.start_centre, f.flyout_centre), (WINDOWS.flags.start_centre, WINDOWS.flags.flyout_centre));
    assert!(def(&PopoverStyle::Soft) == &SOFT);
}

#[test]
fn soft_resolves_to_the_design_colours() {
    let theme = Theme { popover_style: PopoverStyle::Soft, ..Theme::default() };
    for (dark, surface, border, hover, field) in
        [(true, 0x2A2A2E, 0x3B3B3E, 0x3E3E42, 0x3B3B3E), (false, 0xFAFAFC, 0xE6E6E8, 0xEBEBED, 0xEDEDEF)]
    {
        let p = popover_palette(&theme, dark, 0x22D3EE);
        // One flat surface, and no divider line: it is the surface colour.
        assert_eq!([p.surface, p.band, p.flyout], [surface; 3], "dark {dark}");
        assert_eq!(p.divider, surface, "dark {dark}");
        assert_eq!([p.border, p.hover, p.field], [border, hover, field], "dark {dark}");
        assert_eq!(p.field_edge, p.field, "dark {dark}");
        for bg in [p.surface, p.flyout, p.hover] {
            for text in [p.text, p.text_secondary] {
                assert!(contrast(text, bg) >= 5.0, "dark {dark}: {text:06X} on {bg:06X}");
            }
        }
    }
    for (soft, windows) in [(SOFT.dark, WINDOWS.dark), (SOFT.light, WINDOWS.light)] {
        let text = |t: PopoverTokens| [t.text, t.text_secondary, t.text_tertiary, t.text_disabled, t.scroll_thumb];
        assert_eq!(text(soft), text(windows));
        assert_eq!((soft.divider >> 24, soft.band >> 24, soft.card_edge >> 24, soft.field_edge >> 24), (0, 0, 0, 0));
    }
}

#[test]
fn soft_with_a_custom_background_has_no_divider_and_outlines_the_search_box() {
    let theme = Theme { popover_style: PopoverStyle::Soft, background: Some("#102030".into()), ..Theme::default() };
    let p = popover_palette(&theme, true, 1);
    assert_eq!((p.band, p.divider, p.field), (p.surface, p.surface, p.surface));
    assert_ne!(p.field_edge, p.surface);
    // On glass the divider is not drawn either.
    let glass = Theme { popover_style: PopoverStyle::Soft, ..Theme::default() };
    assert_eq!(popover_palette(&glass, true, 1).divider_glass, 0);
    assert_eq!(popover_palette(&glass, false, 1).divider_glass, 0);
}

#[test]
fn soft_labels_fit_at_scaled_dpi() {
    let m = SOFT.metrics;
    // GDI Segoe UI two caption lines: 30 px at 100 %, 38 px at 125 %, 50 px at 150 %. Soft's
    // 100 px tile holds them at every scale, which Windows' 84 px tile does not at 150 %.
    for (percent, two_lines, available) in [(100, 30, 38), (125, 38, 47), (150, 50, 57)] {
        let scale = |value: u16| (u32::from(value) * percent + 50) / 100;
        let room = scale(m.tile_h) - scale(m.tile_icon_top) - scale(m.tile_icon) - scale(m.tile_label_gap);
        assert_eq!(room, available, "{percent}");
        assert!(two_lines <= room, "{percent}");
        assert!(two_lines <= scale(m.row_h), "{percent}");
        // One body line (19 / 24 / 29 px) in an All list row, and its icon; the search text
        // (14 px, 19 / 24 / 29) in the 44 px box.
        assert!(scale(14) * 4 / 3 < scale(m.list_row), "{percent}");
        assert!(scale(m.list_icon) <= scale(m.list_row), "{percent}");
        assert!(scale(14) * 4 / 3 < scale(m.field_h), "{percent}");
        assert!(scale(m.row_icon) <= scale(m.row_h), "{percent}");
    }
    // The pill search box is a half circle at each end, and the pinned tile has the inset of
    // the Windows one so labels do not touch the 12 px fill.
    assert_eq!(m.field_radius * 2, m.field_h);
    assert_eq!(m.item_pad, WINDOWS.metrics.item_pad);
}

#[test]
fn the_other_styles_keep_their_tables() {
    // Adding Soft changes nothing for the styles before it.
    assert!(def(&PopoverStyle::Windows) == &WINDOWS);
    assert!(def(&PopoverStyle::Compact) == &COMPACT);
    assert!(def(&PopoverStyle::Square) == &SQUARE);
    assert!(def(&PopoverStyle::Other("soft ".into())) == &WINDOWS);
    assert_eq!((WINDOWS.metrics.start_w, WINDOWS.metrics.tile_w, WINDOWS.metrics.item_radius), (642, 96, 4));
    assert_eq!((COMPACT.metrics.start_w, COMPACT.metrics.tile_w, COMPACT.metrics.gap), (516, 80, 8));
    assert_eq!((SQUARE.metrics.start_w, SQUARE.metrics.tile_w, SQUARE.metrics.radius), (626, 96, 0));
    assert_eq!(
        (WINDOWS.dark.surface, COMPACT.light.surface, SQUARE.dark.surface),
        (0xFF242424, 0xFFF3F3F3, 0xFF1F1F1F)
    );
    assert_eq!((WINDOWS.flags.bands, COMPACT.flags.bands, SQUARE.flags.bands), (true, true, false));
}
