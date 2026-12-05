use super::*;
use crate::{palette, Config, Theme, ThemeMode};

fn pal(mode: ThemeMode) -> Palette {
    palette(&Theme { mode, ..Theme::default() }, true, None)
}

#[test]
fn missing_style_is_windows_and_written_back() {
    let (cfg, clean) = Config::load_checked(r#"{"taskbar":{"icon_size":32}}"#);
    assert!(clean);
    assert_eq!(cfg.taskbar.button_style, ButtonStyle::Windows);
    assert!(!cfg.taskbar.button_style.is_classic());
    let json: serde_json::Value = serde_json::from_str(&cfg.to_json().unwrap()).unwrap();
    assert_eq!(json["taskbar"]["button_style"], "windows");
}

#[test]
fn names_round_trip_and_unknown_draws_as_windows() {
    for (text, style) in [
        ("windows", ButtonStyle::Windows),
        ("classic", ButtonStyle::Classic),
        ("glass", ButtonStyle::Other("glass".into())),
    ] {
        let src = format!(r#"{{"taskbar":{{"button_style":"{text}"}}}}"#);
        let (cfg, clean) = Config::load_checked(&src);
        assert!(clean);
        assert_eq!(cfg.taskbar.button_style, style);
        assert_eq!(cfg.taskbar.button_style.name(), text);
        let (back, _) = Config::load_checked(&cfg.to_json().unwrap());
        assert_eq!(back.taskbar.button_style, style);
    }
    assert!(ButtonStyle::Classic.is_classic());
    assert!(!ButtonStyle::Other("classic ".into()).is_classic());
}

#[test]
fn dark_colours_match_the_windows_11_taskbar() {
    // Measured on the Windows 11 dark taskbar over #1C1C1C.
    let c = button_colours(&pal(ThemeMode::Dark));
    assert_eq!((c.active, c.edge_top, c.edge), (0x292929, 0x383838, 0x2F2F2F));
    assert_eq!((c.hover, c.pressed), (0x2D2D2D, 0x242424));
    assert!(c.hover > c.active && c.pressed < c.active);
    assert_eq!((c.pill, c.pill_active), (0x8E8E8E, 0x22D3EE));
    // The taskbar's top line on the same capture.
    assert_eq!(c.bar_line, 0x404040);
}

#[test]
fn light_colours_whiten_plates_and_darken_the_outline() {
    let p = pal(ThemeMode::Light);
    let c = button_colours(&p);
    assert_eq!((c.active, c.hover, c.pressed), (0xFBFBFB, 0xFEFEFE, 0xF5F5F5));
    assert_eq!((c.edge_top, c.edge), (0xE4E4E4, 0xDADADA));
    assert_eq!(c.pill, p.indicator);
    // The same 40 % #757575 stroke over the light bar.
    assert_eq!(c.bar_line, 0xBFBFBF);
}

#[test]
fn custom_bar_colour_picks_the_side_by_luma() {
    let mut th = Theme { mode: ThemeMode::Light, ..Theme::default() };
    th.background = Some("#102030".into());
    let p = palette(&th, false, None);
    assert!(bar_is_dark(&p));
    let c = button_colours(&p);
    assert!(luma(c.active) > luma(p.bar_bg) && luma(c.hover) > luma(c.active));
    th.background = Some("#E8E0D0".into());
    let p = palette(&th, true, None);
    assert!(!bar_is_dark(&p));
    assert!(luma(button_colours(&p).edge) < luma(p.bar_bg));
}

/// Bar, text and the three plate fills, as luma.
fn state_lumas(bar: &str, mode: ThemeMode) -> [u32; 4] {
    let mut th = Theme { mode, ..Theme::default() };
    th.background = Some(bar.into());
    let p = palette(&th, mode == ThemeMode::Dark, None);
    let c = button_colours(&p);
    [luma(p.bar_bg), luma(c.active), luma(c.hover), luma(c.pressed)]
}

#[test]
fn state_fills_stay_apart_on_any_bar() {
    for (bar, mode) in [
        ("#FFFFFF", ThemeMode::Light),
        ("#FAFAFA", ThemeMode::Light),
        ("#F3F3F3", ThemeMode::Light),
        ("#F0F0F0", ThemeMode::Light),
        ("#D0D0D0", ThemeMode::Light),
        ("#1C1C1C", ThemeMode::Dark),
        ("#000000", ThemeMode::Dark),
    ] {
        let l = state_lumas(bar, mode);
        for i in 0..4 {
            for j in i + 1..4 {
                assert!(l[i].abs_diff(l[j]) >= 3, "{bar}: lumas {l:?}");
            }
        }
        // Hover moves furthest from the bar and pressed least, on both sides.
        let d = |v: u32| v.abs_diff(l[0]);
        assert!(d(l[2]) > d(l[1]) && d(l[1]) > d(l[3]), "{bar}: lumas {l:?}");
    }
}

#[test]
fn white_bar_darkens_plates_and_keeps_the_outline_darker() {
    let mut th = Theme { mode: ThemeMode::Light, ..Theme::default() };
    th.background = Some("#FFFFFF".into());
    let p = palette(&th, false, None);
    let c = button_colours(&p);
    assert_eq!((c.active, c.hover, c.pressed), (0xF2F2F2, 0xECECEC, 0xF7F7F7));
    assert_eq!((c.edge_top, c.edge), (0xE8E8E8, 0xDBDBDB));
    assert!(luma(c.edge) < luma(c.hover) && luma(c.edge_top) < luma(c.hover));
}

#[test]
fn accent_pill_shade_reads_light_2_and_dark_1() {
    // The default blue accent's `AccentPalette`.
    let v = [
        0x99, 0xEB, 0xFF, 0, 0x4C, 0xC2, 0xFF, 0, 0x00, 0x91, 0xF8, 0, 0x00, 0x78, 0xD4, 0, 0x00, 0x67, 0xC0, 0, 0x00,
        0x3E, 0x92, 0, 0x00, 0x1A, 0x68, 0, 0xF7, 0x63, 0x0C, 0,
    ];
    assert_eq!(accent_pill_shade(&v, true), Some(0x4CC2FF));
    assert_eq!(accent_pill_shade(&v, false), Some(0x0067C0));
    assert_eq!(accent_pill_shade(&v[..16], false), None);
    assert_eq!(accent_pill_shade(&[], true), None);
}

#[test]
fn accent_pill_defaults_to_the_accent() {
    let p = pal(ThemeMode::Dark);
    assert_eq!(p.accent_pill, p.accent);
}
