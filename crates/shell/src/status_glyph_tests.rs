use super::*;

fn vol(percent: u8, muted: bool) -> u16 {
    volume_glyph(Volume::Live { percent, muted })
}

fn wifi(bars: Option<u8>) -> u16 {
    network_glyph(Network::Connected { transport: Transport::Wifi, internet: true, bars })
}

fn bat(percent: Option<u8>, power: Power) -> u16 {
    battery_glyph(&Battery { percent, power, secs_left: None })
}

#[test]
fn volume_scalar_rounds_and_clamps() {
    assert_eq!([0.0, 0.004, 0.005, 0.334, 0.335, 0.999, 1.0].map(percent_of), [0, 0, 1, 33, 34, 100, 100]);
    assert_eq!([-0.5, 1.5, f32::NAN].map(percent_of), [0, 100, 0]);
}

#[test]
fn volume_level_boundaries() {
    let cases = [(0, 0xE992), (1, 0xE993), (33, 0xE993), (34, 0xE994), (66, 0xE994), (67, 0xE995), (100, 0xE995)];
    for (p, cp) in cases {
        assert_eq!(vol(p, false), cp, "{p}%");
    }
}

#[test]
fn mute_wins_over_any_level() {
    for p in [0, 1, 50, 100] {
        assert_eq!(vol(p, true), cp::MUTE);
    }
    assert_eq!(volume_glyph(Volume::Unavailable), cp::VOLUME_DISABLED);
}

#[test]
fn wifi_bar_buckets() {
    let cases = [(0, 0xE872), (1, 0xE872), (2, 0xE873), (3, 0xE874), (4, 0xE701), (5, 0xE701)];
    for (b, cp) in cases {
        assert_eq!(wifi(Some(b)), cp, "{b} bars");
    }
    // Without a verified signal wake the full Wi-Fi glyph ships.
    assert_eq!(wifi(None), cp::WIFI);
}

#[test]
fn network_transports_and_unknowns() {
    let wired = Network::Connected { transport: Transport::Ethernet, internet: false, bars: None };
    let vpn = Network::Connected { transport: Transport::Other, internet: true, bars: None };
    assert_eq!(network_glyph(wired), cp::ETHERNET);
    assert_eq!(network_glyph(vpn), cp::GLOBE);
    assert_eq!(network_glyph(Network::Disconnected), cp::GLOBE);
    assert_eq!(network_glyph(Network::Unknown), cp::GLOBE);
}

#[test]
fn battery_levels_on_battery_and_plugged_in() {
    for power in [Power::OnBattery, Power::PluggedIn, Power::Unknown] {
        assert_eq!(bat(Some(0), power), 0xE850);
        assert_eq!(bat(Some(9), power), 0xE850);
        assert_eq!(bat(Some(10), power), 0xE851);
        assert_eq!(bat(Some(64), power), 0xE856);
        assert_eq!(bat(Some(99), power), 0xE859);
        assert_eq!(bat(Some(100), power), 0xE83F);
    }
    // Out-of-range readings count as full.
    assert_eq!(bat(Some(140), Power::OnBattery), 0xE83F);
}

#[test]
fn charger_glyphs() {
    let c = |p| bat(Some(p), Power::Charging);
    assert_eq!([0, 9, 10, 80, 89].map(c), [0xE85A, 0xE85A, 0xE85B, 0xE862, 0xE862]);
    assert_eq!([90, 99, 100].map(c), [0xE83E, 0xE83E, 0xEA93]);
}

#[test]
fn battery_unknowns() {
    assert_eq!(bat(None, Power::Unknown), cp::BATTERY_UNKNOWN);
    assert_eq!(bat(None, Power::Charging), cp::BATTERY_UNKNOWN);
}

#[test]
fn every_glyph_is_listed_once() {
    let s = Status::default();
    for item in StatusItem::ALL {
        assert!(GLYPHS.contains(&glyph(item, &s)), "{item:?}");
    }
    for (i, g) in GLYPHS.iter().enumerate() {
        assert!(!GLYPHS[..i].contains(g), "{g:X} twice");
    }
    assert!((0..=100).all(|p| GLYPHS.contains(&bat(Some(p), Power::Charging))));
    assert!((0..=100).all(|p| GLYPHS.contains(&bat(Some(p), Power::OnBattery))));
    assert!((0..=100).all(|p| GLYPHS.contains(&vol(p, false))));
}
