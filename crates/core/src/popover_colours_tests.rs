use super::*;
use crate::WINDOWS;
#[test]
fn windows_palette_is_unchanged() {
    let rows = [
        (true, [0x242424, 0x1C1C1C, 0x2C2C2C, 0x191919, 0x2F2F2F, 0x313131, 0x1D1D1D]),
        (false, [0xF3F3F3, 0xEEEEEE, 0xF9F9F9, 0xE0E0E0, 0xE5E5E5, 0xEAEAEA, 0xFAFAFA]),
    ];
    for (dark, want) in rows {
        let p = popover_palette(&Theme::default(), dark, 0x22D3EE);
        assert_eq!([p.surface, p.band, p.flyout, p.divider, p.border, p.hover, p.field], want, "dark {dark}");
    }
}
#[test]
fn a_transparent_divider_draws_no_lines() {
    let plain = Theme::default();
    let custom = Theme { background: Some("#102030".into()), ..Theme::default() };
    for (dark, tokens) in [(true, WINDOWS.dark), (false, WINDOWS.light)] {
        let none = PopoverTokens { divider: 0, ..tokens };
        let p = resolve(none, &plain, dark, 1);
        assert_eq!((p.divider, p.divider_glass), (p.band, 0), "dark {dark}");
        let p = resolve(none, &custom, dark, 1);
        assert_eq!((p.divider, p.divider_glass), (p.surface, 0), "dark {dark}");
        assert_ne!(p.border, p.surface);
        let p = resolve(tokens, &custom, dark, 1);
        assert_ne!(p.divider, p.surface);
        assert_ne!(p.divider_glass, 0);
    }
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
#[test]
fn accent_mark_keeps_contrast_on_the_hover_fill() {
    // Enough contrast already: unchanged, in either mode.
    assert_eq!(accent_on(0x22D3EE, 0x313131, MARK_CONTRAST), 0x22D3EE);
    assert_eq!(accent_on(0x005FB8, 0xEAEAEA, MARK_CONTRAST), 0x005FB8);
    // Cyan on the light hover fill darkens, only as far as needed.
    let c = accent_on(0x22D3EE, 0xEAEAEA, MARK_CONTRAST);
    assert!(contrast(c, 0xEAEAEA) >= MARK_CONTRAST);
    let step = (1..=20u8).find(|&i| mix(0x22D3EE, 0, i * 5) == c).unwrap();
    assert!(contrast(mix(0x22D3EE, 0, (step - 1) * 5), 0xEAEAEA) < MARK_CONTRAST);
    // A dark accent on a dark fill lightens.
    let c = accent_on(0x101860, 0x313131, MARK_CONTRAST);
    assert!(contrast(c, 0x313131) >= MARK_CONTRAST);
    assert!(luminance_order(c, 0x101860));
    // Unreachable minimum: the end of the ramp.
    assert_eq!(accent_on(0x808080, 0x808080, 30.0), 0x000000);
    let t = Theme { mode: crate::ThemeMode::Light, ..Theme::default() };
    let p = popover_palette(&t, false, 0x22D3EE);
    assert_eq!(p.hover, 0xEAEAEA);
    assert!(contrast(p.accent_mark, p.hover) >= MARK_CONTRAST);
    assert_eq!(popover_palette(&t, true, 0x22D3EE).accent_mark, 0x22D3EE);
}
fn luminance_order(lighter: u32, darker: u32) -> bool {
    contrast(lighter, 0) > contrast(darker, 0)
}
#[test]
fn avatar_sits_between_band_and_text_and_keeps_the_initials_readable() {
    let t = Theme::default();
    for dark in [true, false] {
        let p = popover_palette(&t, dark, 1);
        assert_eq!(p.avatar, mix(p.band, p.text, AVATAR_MIX));
        assert_ne!(p.avatar, p.band);
        assert!(contrast(p.text, p.avatar) >= 4.5, "dark {dark}");
    }
}
#[test]
fn glass_divider_is_text_at_low_alpha() {
    let t = Theme::default();
    assert_eq!(popover_palette(&t, true, 1).divider_glass, 0x33FFFFFF);
    let light = popover_palette(&t, false, 1);
    assert_eq!(light.divider_glass, 0x3300_0000 | light.text);
}
