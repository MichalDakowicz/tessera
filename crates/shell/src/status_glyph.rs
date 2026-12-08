//! What each status cell shows: the latest snapshots of the status sources and the pure
//! mapping from a snapshot to its Segoe Fluent Icons code point. Unit tested in
//! `status_glyph_tests.rs`.

use crate::status_layout::{StatusItem, StatusMask};

/// The default audio endpoint's volume.
#[allow(dead_code)] // Set by the audio, network and power units (6, 7, 9).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Volume {
    /// No live endpoint: the cell still opens Quick Settings but ignores the wheel.
    #[default]
    Unavailable,
    Live {
        /// Master volume, rounded percent 0–100 (see `percent_of`).
        percent: u8,
        muted: bool,
    },
}

/// The kind of link the preferred connection runs over.
#[allow(dead_code)] // Set by the audio, network and power units (6, 7, 9).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Transport {
    Wifi,
    Ethernet,
    /// Unclassified, a VPN adapter included: drawn with the generic network glyph.
    Other,
}

#[allow(dead_code)] // Set by the audio, network and power units (6, 7, 9).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Network {
    /// The providers failed: no state is known.
    #[default]
    Unknown,
    /// Known loss of connectivity.
    Disconnected,
    Connected {
        transport: Transport,
        /// Internet reachable, not just a local link.
        internet: bool,
        /// Wi-Fi signal bars 0–5, when a signal wake has been verified; otherwise None.
        bars: Option<u8>,
    },
}

/// What the charger is doing, as far as Windows reports it.
#[allow(dead_code)] // Set by the audio, network and power units (6, 7, 9).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Power {
    /// A read failed or the flags were unknown.
    #[default]
    Unknown,
    OnBattery,
    PluggedIn,
    Charging,
}

/// A present system battery. Absent batteries have no cell at all.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Battery {
    /// 0–100, None when Windows did not supply it.
    pub percent: Option<u8>,
    pub power: Power,
    /// Estimated time left on battery, seconds; None when Windows has no estimate.
    pub secs_left: Option<u32>,
}

/// The status sources' latest snapshots and the effective item mask. Filled by the source
/// units; until they run the mask stays empty and no cell is laid out.
#[derive(Default)]
pub(crate) struct Status {
    /// Items that want a cell: enabled in config and, for the battery, present.
    pub mask: StatusMask,
    pub volume: Volume,
    pub network: Network,
    /// Wi-Fi SSID or network name of the preferred connection; may be empty.
    pub net_name: String,
    pub battery: Battery,
}

/// Rounded percent of a 0–1 volume scalar, clamped; NaN reads as 0.
#[allow(dead_code)] // Set by the audio, network and power units (6, 7, 9).
pub(crate) fn percent_of(scalar: f32) -> u8 {
    if scalar.is_nan() {
        return 0;
    }
    (scalar.clamp(0.0, 1.0) * 100.0).round() as u8
}

/// Segoe Fluent Icons code points (the same in Segoe MDL2 Assets).
pub(crate) mod cp {
    pub const MUTE: u16 = 0xE74F;
    pub const VOLUME: [u16; 4] = [0xE992, 0xE993, 0xE994, 0xE995];
    pub const VOLUME_DISABLED: u16 = 0xEA85;
    pub const WIFI_BARS: [u16; 3] = [0xE872, 0xE873, 0xE874];
    pub const WIFI: u16 = 0xE701;
    pub const ETHERNET: u16 = 0xE839;
    pub const GLOBE: u16 = 0xE774;
    /// `E850`–`E859` for levels 0–9; level 10 is `BATTERY_FULL`.
    pub const BATTERY_0: u16 = 0xE850;
    pub const BATTERY_FULL: u16 = 0xE83F;
    /// `E85A`–`E862` for levels 0–8; level 9 is `CHARGING_9`, level 10 `CHARGING_FULL`.
    pub const CHARGING_0: u16 = 0xE85A;
    pub const CHARGING_9: u16 = 0xE83E;
    pub const CHARGING_FULL: u16 = 0xEA93;
    pub const BATTERY_UNKNOWN: u16 = 0xE996;
    pub const ACTION_CENTER: u16 = 0xE91C;
}

/// Every code point a status cell can draw, in the order `Cover` keeps its bits.
#[rustfmt::skip]
pub(crate) const GLYPHS: [u16; 36] = [
    // Volume: mute, the four levels, no endpoint.
    0xE74F, 0xE992, 0xE993, 0xE994, 0xE995, 0xEA85,
    // Network: Wi-Fi bars, full Wi-Fi, Ethernet, globe.
    0xE872, 0xE873, 0xE874, 0xE701, 0xE839, 0xE774,
    // Battery levels 0-10, then charging levels 0-10, then unknown.
    0xE850, 0xE851, 0xE852, 0xE853, 0xE854, 0xE855, 0xE856, 0xE857, 0xE858, 0xE859, 0xE83F,
    0xE85A, 0xE85B, 0xE85C, 0xE85D, 0xE85E, 0xE85F, 0xE860, 0xE861, 0xE862, 0xE83E, 0xEA93,
    0xE996,
    // Notification Center.
    0xE91C,
];

/// The code point for `item` in the snapshots of `s`, before font coverage is applied.
pub(crate) fn glyph(item: StatusItem, s: &Status) -> u16 {
    match item {
        StatusItem::Volume => volume_glyph(s.volume),
        StatusItem::Network => network_glyph(s.network),
        StatusItem::Battery => battery_glyph(&s.battery),
        StatusItem::Notifications => cp::ACTION_CENTER,
    }
}

fn volume_glyph(v: Volume) -> u16 {
    match v {
        Volume::Unavailable => cp::VOLUME_DISABLED,
        Volume::Live { muted: true, .. } => cp::MUTE,
        Volume::Live { percent: 0, .. } => cp::VOLUME[0],
        Volume::Live { percent: 1..=33, .. } => cp::VOLUME[1],
        Volume::Live { percent: 34..=66, .. } => cp::VOLUME[2],
        Volume::Live { .. } => cp::VOLUME[3],
    }
}

fn network_glyph(n: Network) -> u16 {
    match n {
        Network::Connected { transport: Transport::Wifi, bars, .. } => match bars {
            Some(0 | 1) => cp::WIFI_BARS[0],
            Some(2) => cp::WIFI_BARS[1],
            Some(3) => cp::WIFI_BARS[2],
            _ => cp::WIFI,
        },
        Network::Connected { transport: Transport::Ethernet, .. } => cp::ETHERNET,
        _ => cp::GLOBE,
    }
}

fn battery_glyph(b: &Battery) -> u16 {
    let Some(p) = b.percent else { return cp::BATTERY_UNKNOWN };
    let level = p.min(100) / 10;
    match (b.power == Power::Charging, level) {
        (false, 10) => cp::BATTERY_FULL,
        (false, n) => cp::BATTERY_0 + n as u16,
        (true, 10) => cp::CHARGING_FULL,
        (true, 9) => cp::CHARGING_9,
        (true, n) => cp::CHARGING_0 + n as u16,
    }
}

#[cfg(test)]
#[path = "status_glyph_tests.rs"]
mod tests;
