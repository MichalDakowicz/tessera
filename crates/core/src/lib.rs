//! Config schema shared by the shell and the config app.
//!
//! The config app writes `config.json`; the shell watches the file and reloads.
//! A grid is a named set of slots. A slot is an app, a folder shortcut, or a
//! group (an "app folder", e.g. all agents in one slot). A grid is placed
//! either inside the taskbar or as its own bar next to the start button/tray.

use serde::{Deserialize, Serialize};

mod palette;
mod taskbar;
mod theme;

pub use palette::*;
pub use taskbar::*;
pub use theme::*;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub theme: Theme,
    pub taskbar: Taskbar,
    pub grids: Vec<Grid>,
    pub search: Search,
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
#[serde(default)]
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

    /// Clamp every numeric field into its valid range and drop invalid colours.
    pub fn sanitized(mut self) -> Config {
        self.theme.sanitize();
        self.taskbar.sanitize();
        self
    }

    /// Parse config text the way the shell wants it: BOM stripped, values
    /// clamped, and any parse error falls back to the defaults.
    pub fn load_lenient(text: &str) -> Config {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        match Config::from_json(text) {
            Ok(c) => c.sanitized(),
            Err(_) => Config::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = r##"{
  "theme": {"mode": "dark", "accent": "#22D3EE", "backdrop": "solid", "corner_radius": 8},
  "taskbar": {"position": "bottom", "icon_size": 32, "start_button": "left", "sync_windows_pins": true},
  "grids": [{"name": "g", "placement": "in_taskbar", "columns": 2, "rows": 1,
             "slots": [{"kind": "app", "path": "C:\\a.exe", "label": null}, {"kind": "empty"}]}],
  "search": {"enabled": true, "sort": "relevance", "index_paths": []}
}"##;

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

    #[test]
    fn roundtrip_fully_populated() {
        let c = Config {
            theme: Theme {
                mode: ThemeMode::Light,
                accent: "#112233".into(),
                accent_source: AccentSource::System,
                backdrop: Backdrop::Mica,
                corner_radius: 12,
                opacity: 70,
                background: Some("#010203".into()),
                foreground: Some("#FEFDFC".into()),
            },
            taskbar: Taskbar {
                position: Edge::Top,
                icon_size: 40,
                start_button: Anchor::Center,
                sync_windows_pins: false,
                button_spacing: 9,
                floating: true,
                margin: 20,
                labels: Labels::Titles,
                label_width: 200,
                show_start: false,
                show_clock: false,
                clock: Clock { hour24: false, show_date: false },
            },
            ..Config::default()
        };
        let back = Config::from_json(&c.to_json().unwrap()).unwrap();
        assert_eq!(back.to_json().unwrap(), c.to_json().unwrap());
        assert_eq!(back.taskbar.clock, c.taskbar.clock);
        assert_eq!(back.theme.accent_source, AccentSource::System);
    }

    #[test]
    fn old_config_gets_new_defaults() {
        let c = Config::load_lenient(OLD);
        assert_eq!(c.theme.mode, ThemeMode::Dark);
        assert_eq!(c.theme.accent_source, AccentSource::Custom);
        assert_eq!(c.theme.opacity, 100);
        assert!(c.theme.background.is_none() && c.theme.foreground.is_none());
        assert_eq!(c.taskbar.icon_size, 32);
        assert_eq!(c.taskbar.button_spacing, 4);
        assert!(!c.taskbar.floating);
        assert_eq!(c.taskbar.margin, 8);
        assert_eq!(c.taskbar.labels, Labels::Icons);
        assert_eq!(c.taskbar.label_width, 160);
        assert!(c.taskbar.show_start && c.taskbar.show_clock);
        assert_eq!(c.taskbar.clock, Clock { hour24: true, show_date: true });
        assert_eq!(c.grids.len(), 1);
    }

    #[test]
    fn empty_objects_equal_defaults() {
        let t: Taskbar = serde_json::from_str("{}").unwrap();
        let th: Theme = serde_json::from_str("{}").unwrap();
        assert_eq!(serde_json::to_string(&t).unwrap(), serde_json::to_string(&Taskbar::default()).unwrap());
        assert_eq!(serde_json::to_string(&th).unwrap(), serde_json::to_string(&Theme::default()).unwrap());
        assert_eq!(Taskbar::default().icon_size, 24);
    }

    #[test]
    fn empty_object_is_default_config() {
        let c = Config::from_json("{}").unwrap();
        assert_eq!(c.to_json().unwrap(), Config::default().to_json().unwrap());
    }

    #[test]
    fn partial_config_keeps_given_and_defaults_rest() {
        let c = Config::from_json(r#"{"taskbar":{"position":"top"}}"#).unwrap();
        assert_eq!(c.taskbar.position, Edge::Top);
        assert!(c.grids.is_empty());
        assert!(c.search.enabled);
        assert_eq!(c.theme.accent, Theme::default().accent);
        let s = Config::from_json(r#"{"search":{"enabled":false}}"#).unwrap();
        assert!(!s.search.enabled && s.search.index_paths.is_empty());
    }

    #[test]
    fn bom_is_stripped() {
        let text = format!("\u{feff}{OLD}");
        assert!(Config::from_json(&text).is_err());
        assert_eq!(Config::load_lenient(&text).grids.len(), 1);
    }

    #[test]
    fn broken_or_empty_gives_default() {
        assert_eq!(Config::load_lenient("{ nope").theme.accent, "#22D3EE");
        assert!(Config::load_lenient("").grids.is_empty());
    }

    #[test]
    fn sanitize_clamps_and_drops_bad_hex() {
        let mut c = Config::default();
        c.theme.opacity = 5;
        c.theme.corner_radius = 99;
        c.theme.accent = "nope".into();
        c.theme.background = Some("#12".into());
        c.theme.foreground = Some("#GGGGGG".into());
        c.taskbar.icon_size = 200;
        c.taskbar.margin = 99;
        c.taskbar.button_spacing = 50;
        c.taskbar.label_width = 10;
        let c = c.sanitized();
        assert_eq!((c.theme.opacity, c.theme.corner_radius), (30, 24));
        assert_eq!(c.theme.accent, "#22D3EE");
        assert!(c.theme.background.is_none() && c.theme.foreground.is_none());
        assert_eq!((c.taskbar.icon_size, c.taskbar.margin), (64, 32));
        assert_eq!((c.taskbar.button_spacing, c.taskbar.label_width), (16, 80));
        let mut lo = Config::default();
        lo.taskbar.icon_size = 1;
        lo.taskbar.label_width = 999;
        let lo = lo.sanitized();
        assert_eq!((lo.taskbar.icon_size, lo.taskbar.label_width), (16, 320));
    }

    #[test]
    fn sanitize_keeps_valid_values() {
        let mut c = Config::default();
        c.theme.background = Some("#abcdef".into());
        let c = c.sanitized();
        assert_eq!(c.theme.background.as_deref(), Some("#abcdef"));
    }

    #[test]
    fn parse_hex_cases() {
        assert_eq!(parse_hex("#22D3EE"), Some(0x22D3EE));
        assert_eq!(parse_hex("22d3ee"), Some(0x22D3EE));
        assert_eq!(parse_hex("#000000"), Some(0));
        assert_eq!(parse_hex("#FFF"), None);
        assert_eq!(parse_hex("#1234567"), None);
        assert_eq!(parse_hex("#12345G"), None);
        assert_eq!(parse_hex(""), None);
        assert_eq!(parse_hex("#+12345"), None);
    }
}
