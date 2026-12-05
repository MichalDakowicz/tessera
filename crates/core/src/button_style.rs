//! Taskbar button look: the setting, and the colours of the Windows 11 style derived from the
//! bar palette.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::Palette;

/// How bar buttons draw their face and running indicator. Unknown names round-trip and
/// resolve to Windows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ButtonStyle {
    /// Windows 11 taskbar buttons: a lighter rounded plate on the focused app with a short
    /// accent pill, a small grey pill on running apps.
    #[default]
    Windows,
    /// tessera's first look: long accent bar, stacked card on the right. Needs work.
    Classic,
    Other(String),
}

impl ButtonStyle {
    /// The value as written in `config.json`.
    pub fn name(&self) -> &str {
        match self {
            Self::Windows => "windows",
            Self::Classic => "classic",
            Self::Other(name) => name,
        }
    }

    /// True only for the classic look; unknown names draw as Windows.
    pub fn is_classic(&self) -> bool {
        matches!(self, Self::Classic)
    }
}

impl Serialize for ButtonStyle {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for ButtonStyle {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        Ok(match name.as_str() {
            "windows" => Self::Windows,
            "classic" => Self::Classic,
            _ => Self::Other(name),
        })
    }
}

/// Colours of the Windows style, all 0xRRGGBB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonColours {
    /// Plate of the focused app.
    pub active: u32,
    /// Plate under the pointer: a step further from the bar than `active`.
    pub hover: u32,
    /// Plate of a held button: a step closer to the bar than `active`.
    pub pressed: u32,
    /// Top row of the plate outline.
    pub edge_top: u32,
    /// Sides and bottom of the plate outline.
    pub edge: u32,
    /// Pill under the focused app.
    pub pill_active: u32,
    /// Pill under a running app that is not focused.
    pub pill: u32,
    /// The line along the bar's inner edge.
    pub bar_line: u32,
}

/// Per channel blend of `a` towards `b` by `pm` per mille, rounded.
fn blend(a: u32, b: u32, pm: u32) -> u32 {
    let ch = |shift: u32| {
        let x = (a >> shift) & 0xFF;
        let y = (b >> shift) & 0xFF;
        ((x * (1000 - pm) + y * pm + 500) / 1000) << shift
    };
    ch(16) | ch(8) | ch(0)
}

/// Rec. 709 luma (0..=255) of a 0xRRGGBB colour.
fn luma(c: u32) -> u32 {
    (((c >> 16) & 0xFF) * 2126 + ((c >> 8) & 0xFF) * 7152 + (c & 0xFF) * 722) / 10_000
}

/// True when the bar is darker than its text, whatever the theme mode says.
pub fn bar_is_dark(p: &Palette) -> bool {
    luma(p.bar_bg) < luma(p.text)
}

const WHITE: u32 = 0xFF_FFFF;

/// The Fluent default surface stroke, #757575, which Windows 11 draws at 40 % along the inner
/// edge of its taskbar in both themes: #404040 over the dark bar.
const STROKE: u32 = 0x75_7575;

/// Whitening a light bar is only visible with this much room below white in every channel;
/// a whiter bar darkens its plates instead.
const WHITEN_ROOM: u32 = 12;

/// Room below white of the brightest channel of `c`.
fn white_room(c: u32) -> u32 {
    255 - ((c >> 16) & 0xFF).max((c >> 8) & 0xFF).max(c & 0xFF)
}

/// Windows 11 taskbar plate colours over the bar colour. On a dark bar the plates and outline
/// are the text colour at low strength (the Fluent subtle fills, about 6 % for the focused
/// plate); on a light bar the plates whiten and the outline darkens. A bar too close to white
/// to whiten visibly gets the Fluent light subtle fills instead: plates a few percent towards
/// the text colour, hover darker than focused and pressed lighter, as on a white control.
pub fn button_colours(p: &Palette) -> ButtonColours {
    let (bg, fg) = (p.bar_bg, p.text);
    let (active, hover, pressed, edge_top, edge) = if bar_is_dark(p) {
        (blend(bg, fg, 57), blend(bg, fg, 75), blend(bg, fg, 35), blend(bg, fg, 123), blend(bg, fg, 84))
    } else if white_room(bg) >= WHITEN_ROOM {
        (blend(bg, WHITE, 700), blend(bg, WHITE, 900), blend(bg, WHITE, 350), blend(bg, fg, 50), blend(bg, fg, 90))
    } else {
        (blend(bg, fg, 50), blend(bg, fg, 75), blend(bg, fg, 30), blend(bg, fg, 90), blend(bg, fg, 140))
    };
    let bar_line = blend(bg, STROKE, 400);
    ButtonColours { active, hover, pressed, edge_top, edge, pill_active: p.accent_pill, pill: p.indicator, bar_line }
}

/// The accent shade Windows draws taskbar pills with, from the 32-byte `AccentPalette`
/// registry value (eight RGBA entries, lightest first): Light 2 on a dark bar, Dark 1 on a
/// light one. None when the value is too short.
pub fn accent_pill_shade(accent_palette: &[u8], dark_bar: bool) -> Option<u32> {
    let i = if dark_bar { 1 } else { 4 } * 4;
    let e = accent_palette.get(i..i + 3)?;
    Some(u32::from(e[0]) << 16 | u32::from(e[1]) << 8 | u32::from(e[2]))
}

#[cfg(test)]
#[path = "button_style_tests.rs"]
mod tests;
