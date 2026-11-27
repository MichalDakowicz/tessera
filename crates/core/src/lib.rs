//! Config schema shared by the shell and the config app.
//!
//! The config app writes `config.json`; the shell watches the file and reloads.
//! A grid is a named set of slots. A slot is an app, a folder shortcut, or a
//! group (an "app folder", e.g. all agents in one slot). A grid is placed
//! either inside the taskbar or as its own bar next to the start button/tray.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
    pub theme: Theme,
    pub taskbar: Taskbar,
    pub grids: Vec<Grid>,
    pub search: Search,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Theme {
    pub mode: ThemeMode,
    pub accent: String,
    pub backdrop: Backdrop,
    pub corner_radius: u8,
}

impl Default for Theme {
    fn default() -> Self {
        Self { mode: ThemeMode::System, accent: "#22D3EE".into(), backdrop: Backdrop::Solid, corner_radius: 8 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

/// Solid is the cheapest; blur effects cost GPU/RAM so they are opt-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Backdrop {
    Solid,
    Acrylic,
    Mica,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Taskbar {
    pub position: Edge,
    pub icon_size: u8,
    pub start_button: Anchor,
    /// Show the pins of the Windows taskbar, in its order, ahead of tessera's own.
    /// One way: tessera reads them and never changes the Windows taskbar.
    #[serde(default = "yes")]
    pub sync_windows_pins: bool,
}

fn yes() -> bool {
    true
}

impl Default for Taskbar {
    fn default() -> Self {
        Self { position: Edge::Bottom, icon_size: 32, start_button: Anchor::Left, sync_windows_pins: true }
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Grid {
    pub name: String,
    pub placement: Placement,
    pub columns: u8,
    pub rows: u8,
    pub slots: Vec<Slot>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    /// Drawn inside the taskbar.
    InTaskbar,
    /// Separate bar next to the start button.
    NextToStart,
    /// Separate bar next to the tray.
    NextToTray,
    /// Inside the start menu.
    StartMenu,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Slot {
    Empty,
    App {
        path: String,
        label: Option<String>,
    },
    Folder {
        path: String,
        label: Option<String>,
    },
    /// One slot that opens a popup of several items.
    Group {
        label: String,
        items: Vec<Slot>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Search {
    pub enabled: bool,
    pub sort: SearchSort,
    pub index_paths: Vec<String>,
}

impl Default for Search {
    fn default() -> Self {
        Self { enabled: true, sort: SearchSort::Relevance, index_paths: vec![] }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchSort {
    Relevance,
    Recent,
    Name,
    Size,
    Modified,
}

impl Config {
    pub fn to_json(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(self)
    }
    pub fn from_json(s: &str) -> serde_json::Result<Self> {
        serde_json::from_str(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut c = Config::default();
        c.grids.push(Grid {
            name: "agents".into(),
            placement: Placement::NextToStart,
            columns: 2,
            rows: 2,
            slots: vec![Slot::Group { label: "Agents".into(), items: vec![Slot::Empty] }],
        });
        let back = Config::from_json(&c.to_json().unwrap()).unwrap();
        assert_eq!(back.grids.len(), 1);
    }
}
