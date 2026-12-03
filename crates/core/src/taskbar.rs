//! Taskbar settings.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Taskbar {
    pub position: Edge,
    /// Icon pixels at 96 dpi, valid 16..=64.
    pub icon_size: u8,
    pub start_button: Anchor,
    /// Show the pins of the Windows taskbar, in its order, ahead of tessera's own.
    /// One way: tessera reads them and never changes the Windows taskbar.
    pub sync_windows_pins: bool,
    /// Gap between buttons, px at 96 dpi, valid 0..=16.
    pub button_spacing: u8,
    pub floating: bool,
    /// Gap from the screen edge when floating, px at 96 dpi, valid 0..=32.
    pub margin: u8,
    pub labels: Labels,
    /// Button width when labels are titles, valid 80..=320.
    pub label_width: u16,
    pub show_start: bool,
    /// Picture on the Start button.
    pub start_icon: StartIcon,
    pub show_clock: bool,
    pub clock: Clock,
}

impl Default for Taskbar {
    fn default() -> Self {
        Self {
            position: Edge::Bottom,
            icon_size: 24,
            start_button: Anchor::Left,
            sync_windows_pins: true,
            button_spacing: 4,
            floating: false,
            margin: 8,
            labels: Labels::Icons,
            label_width: 160,
            show_start: true,
            start_icon: StartIcon::HiddenT,
            show_clock: true,
            clock: Clock::default(),
        }
    }
}

impl Taskbar {
    pub fn sanitize(&mut self) {
        self.icon_size = self.icon_size.clamp(16, 64);
        self.button_spacing = self.button_spacing.min(16);
        self.margin = self.margin.min(32);
        self.label_width = self.label_width.clamp(80, 320);
    }
}

/// The bundled pictures the Start button can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartIcon {
    /// The Windows logo.
    Windows,
    /// tessera's own app icon.
    #[default]
    HiddenT,
    Cube,
    Split,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Labels {
    #[default]
    Icons,
    Titles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clock {
    pub hour24: bool,
    pub show_date: bool,
}

impl Default for Clock {
    fn default() -> Self {
        Self { hour24: true, show_date: true }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    Left,
    Center,
}
