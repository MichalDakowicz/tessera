//! Theme settings and colour parsing.

use serde::{Deserialize, Serialize};

pub const DEFAULT_ACCENT: &str = "#22D3EE";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    #[serde(default, deserialize_with = "crate::popover::lenient")]
    pub popover_style: crate::PopoverStyle,
    pub mode: ThemeMode,
    pub accent: String,
    pub accent_source: AccentSource,
    pub backdrop: Backdrop,
    pub corner_radius: u8,
    /// Bar opacity in percent, valid 30..=100.
    pub opacity: u8,
    /// `#RRGGBB` override for the bar background.
    pub background: Option<String>,
    /// `#RRGGBB` override for the bar text.
    pub foreground: Option<String>,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            popover_style: crate::PopoverStyle::Windows,
            mode: ThemeMode::System,
            accent: DEFAULT_ACCENT.into(),
            accent_source: AccentSource::Custom,
            backdrop: Backdrop::Solid,
            corner_radius: 4,
            opacity: 100,
            background: None,
            foreground: None,
        }
    }
}

impl Theme {
    pub fn sanitize(&mut self) {
        self.corner_radius = self.corner_radius.min(24);
        self.opacity = self.opacity.clamp(30, 100);
        if parse_hex(&self.accent).is_none() {
            self.accent = DEFAULT_ACCENT.into();
        }
        for o in [&mut self.background, &mut self.foreground] {
            if o.as_deref().is_some_and(|s| parse_hex(s).is_none()) {
                *o = None;
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccentSource {
    #[default]
    Custom,
    System,
}

/// Solid is the cheapest; blur effects cost GPU/RAM so they are opt-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Backdrop {
    Solid,
    Acrylic,
    Mica,
}

/// Parse `#RRGGBB` or `RRGGBB` (any case) into 0xRRGGBB.
pub fn parse_hex(s: &str) -> Option<u32> {
    let h = s.strip_prefix('#').unwrap_or(s);
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(h, 16).ok()
}
