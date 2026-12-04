//! Resolved style shared by Start and the anchored flyouts.

use std::mem::size_of_val;

use tessera_core::{def, popover_palette, PopoverFlags, PopoverMetrics, PopoverPalette};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};

use crate::{theme, State};

pub(crate) mod animation;
pub(crate) mod fonts;
pub(crate) mod motion;
pub(crate) mod placement;

/// Pixel metrics and opaque 0xRRGGBB colours, resolved at open for allocation-free paint.
#[derive(Clone, Copy)]
pub(crate) struct Style {
    pub m: Px,
    pub c: PopoverPalette,
    pub f: PopoverFlags,
}

/// All style metrics rounded to whole pixels at the popover's DPI.
#[derive(Clone, Copy)]
#[expect(dead_code, reason = "avatar, card and tray metrics are for later units")]
pub(crate) struct Px {
    pub radius: i32,
    pub item_radius: i32,
    pub gap: i32,
    pub flyout_pad: i32,
    pub flyout_min_w: i32,
    pub flyout_max_w: i32,
    pub start_w: i32,
    pub start_h: i32,
    pub band_h: i32,
    pub footer_h: i32,
    pub content_x: i32,
    pub field_h: i32,
    pub field_x: i32,
    pub field_glyph: i32,
    pub field_text_x: i32,
    pub header_text: i32,
    pub header_x: i32,
    pub header_top: i32,
    pub header_gap: i32,
    pub section_gap: i32,
    pub tile_w: i32,
    pub tile_h: i32,
    pub tile_icon: i32,
    pub tile_icon_top: i32,
    pub tile_label_gap: i32,
    pub row_h: i32,
    pub row_icon: i32,
    pub col_pitch: i32,
    pub list_row: i32,
    pub list_icon: i32,
    pub list_text_x: i32,
    pub cell: i32,
    pub cell_icon: i32,
    pub foot_pad: i32,
    pub foot_btn: i32,
    pub foot_gap: i32,
    pub avatar: i32,
    pub glyph: i32,
    pub chevron: i32,
    pub body_text: i32,
    pub caption_text: i32,
    pub focus_outer: i32,
    pub focus_inner: i32,
    pub sel_pill_w: i32,
    pub sel_pill_h: i32,
    pub thumb_w: i32,
    pub thumb_inset: i32,
}

impl Px {
    pub(crate) fn new(m: &PopoverMetrics, dpi: u32) -> Self {
        let px = |dip| ((u32::from(dip) * dpi + 48) / 96) as i32;
        Self {
            radius: px(m.radius),
            item_radius: px(m.item_radius),
            gap: px(m.gap),
            flyout_pad: px(m.flyout_pad),
            flyout_min_w: px(m.flyout_min_w),
            flyout_max_w: px(m.flyout_max_w),
            start_w: px(m.start_w),
            start_h: px(m.start_h),
            band_h: px(m.band_h),
            footer_h: px(m.footer_h),
            content_x: px(m.content_x),
            field_h: px(m.field_h),
            field_x: px(m.field_x),
            field_glyph: px(m.field_glyph),
            field_text_x: px(m.field_text_x),
            header_text: px(m.header_text),
            header_x: px(m.header_x),
            header_top: px(m.header_top),
            header_gap: px(m.header_gap),
            section_gap: px(m.section_gap),
            tile_w: px(m.tile_w),
            tile_h: px(m.tile_h),
            tile_icon: px(m.tile_icon),
            tile_icon_top: px(m.tile_icon_top),
            tile_label_gap: px(m.tile_label_gap),
            row_h: px(m.row_h),
            row_icon: px(m.row_icon),
            col_pitch: px(m.col_pitch),
            list_row: px(m.list_row),
            list_icon: px(m.list_icon),
            list_text_x: px(m.list_text_x),
            cell: px(m.cell),
            cell_icon: px(m.cell_icon),
            foot_pad: px(m.foot_pad),
            foot_btn: px(m.foot_btn),
            foot_gap: px(m.foot_gap),
            avatar: px(m.avatar),
            glyph: px(m.glyph),
            chevron: px(m.chevron),
            body_text: px(m.body_text),
            caption_text: px(m.caption_text),
            focus_outer: px(m.focus_outer),
            focus_inner: px(m.focus_inner),
            sel_pill_w: px(m.sel_pill_w),
            sel_pill_h: px(m.sel_pill_h),
            thumb_w: px(m.thumb_w),
            thumb_inset: px(m.thumb_inset),
        }
    }
}

pub(crate) fn resolve(s: &State) -> Style {
    let theme = &s.cfg.theme;
    let d = def(&theme.popover_style);
    Style { m: Px::new(&d.metrics, s.dpi), c: popover_palette(theme, s.pal.dark, s.pal.accent), f: d.flags }
}

/// Request DWM rounding and, if accepted, the palette's border. The result reports whether
/// DWM accepted rounding. For the system shadow, register the class with CS_DROPSHADOW when
/// `st.f.dwm_shadow` is set. Windows then follows the user's shadow preference.
///
/// `hwnd` must be a live popover window. The attribute pointers remain valid for each call.
pub(crate) unsafe fn frame(hwnd: HWND, st: &Style) -> bool {
    if !st.f.dwm_round {
        return false;
    }
    let corner = DWMWCP_ROUND;
    if DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        std::ptr::from_ref(&corner).cast(),
        size_of_val(&corner) as u32,
    )
    .is_err()
    {
        return false;
    }
    let border = theme::rgb(st.c.border);
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_BORDER_COLOR,
        std::ptr::from_ref(&border).cast(),
        size_of_val(&border) as u32,
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_core::WINDOWS;

    #[test]
    fn rounds_pixel_metrics_at_fractional_scales() {
        let base = Px::new(&WINDOWS.metrics, 96);
        let scaled = Px::new(&WINDOWS.metrics, 120);
        assert_eq!((base.start_w, base.start_h, base.radius, base.gap), (642, 726, 8, 12));
        assert_eq!((scaled.start_w, scaled.start_h, scaled.radius, scaled.gap), (803, 908, 10, 15));
        assert_eq!(Px::new(&WINDOWS.metrics, 144).radius, 12);
    }

    #[test]
    fn resolves_the_compact_style() {
        crate::STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.cfg.theme.popover_style = tessera_core::PopoverStyle::Compact;
            s.dpi = 120;
            let style = resolve(&s);
            assert_eq!((style.m.start_w, style.m.start_h, style.m.gap, style.m.list_row), (645, 700, 10, 38));
            assert_eq!(style.f, tessera_core::COMPACT.flags);
        });
    }

    #[test]
    fn pinned_columns_hold_at_every_dpi() {
        for d in [&WINDOWS, &tessera_core::COMPACT] {
            for dpi in 96..=480 {
                let m = Px::new(&d.metrics, dpi);
                assert_eq!((m.start_w - 2 * m.content_x) / m.tile_w, 6, "width {} at {dpi}", d.metrics.start_w);
            }
        }
    }

    #[test]
    fn resolves_the_current_mode_and_accent() {
        crate::STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.cfg.theme.accent_source = tessera_core::AccentSource::System;
            for (dark, surface, border) in [(true, 0x242424, 0x2F2F2F), (false, 0xF3F3F3, 0xE5E5E5)] {
                s.pal = tessera_core::palette(&s.cfg.theme, dark, Some(0x224466));
                let style = resolve(&s);
                assert_eq!((style.c.surface, style.c.border, style.c.accent), (surface, border, 0x224466));
                assert_eq!(style.f, WINDOWS.flags);
            }
        });
    }
}
