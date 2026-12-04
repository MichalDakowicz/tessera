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
    for d in [&WINDOWS, &tessera_core::COMPACT, &tessera_core::SQUARE] {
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

#[test]
fn square_keeps_the_windows_gap_on_every_edge_and_the_animation() {
    use placement::{place, Kind};
    use tessera_core::{Edge, SQUARE};
    use windows::Win32::Foundation::RECT;

    let m = Px::new(&SQUARE.metrics, 96);
    assert_eq!((m.gap, SQUARE.flags.anim, SQUARE.flags.dwm_round), (12, true, false));
    let work = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
    let button = RECT { left: 0, top: 1040, right: 48, bottom: 1080 };
    let at = |edge| place(Kind::Flyout, edge, work, button, 240, 200, m.gap);
    assert_eq!(at(Edge::Bottom).bottom, work.bottom - 12);
    assert_eq!(at(Edge::Top).top, work.top + 12);
    assert_eq!(at(Edge::Left).left, work.left + 12);
    assert_eq!(at(Edge::Right).right, work.right - 12);
}
