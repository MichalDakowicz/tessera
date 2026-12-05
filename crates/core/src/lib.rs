//! Config schema shared by the shell and the config app.
//!
//! The config app writes `config.json`; the shell watches the file and reloads.
//! A grid is a named set of slots. A slot is an app, a folder shortcut, or a
//! group (an "app folder", e.g. all agents in one slot). A grid is placed
//! either inside the taskbar or as its own bar next to the start button/tray.

use serde::{Deserialize, Serialize};

mod button_style;
mod file;
mod folder_open;
mod palette;
mod pins;
mod popover;
mod popover_colours;
mod popover_compact;
mod popover_soft;
mod popover_square;
mod popover_style;
mod popover_windows;
mod strict;
mod taskbar;
mod theme;

pub use button_style::*;
pub use file::*;
pub use folder_open::FolderOpen;
pub use palette::*;
pub use pins::*;
pub use popover::*;
pub use popover_colours::*;
pub use popover_compact::COMPACT;
pub use popover_soft::SOFT;
pub use popover_square::SQUARE;
pub use popover_style::PopoverStyle;
pub use taskbar::*;
pub use theme::*;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub theme: Theme,
    pub taskbar: Taskbar,
    pub grids: Vec<Grid>,
    pub search: Search,
    pub start: Start,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
        #[serde(
            default,
            deserialize_with = "folder_open::deserialize",
            skip_serializing_if = "FolderOpen::is_default"
        )]
        open: FolderOpen,
    },
    /// One slot that opens a popup of several items.
    Group {
        label: String,
        items: Vec<Slot>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Search {
    pub enabled: bool,
    #[serde(deserialize_with = "deserialize_search_sort")]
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

// Legacy "recent" used modification time; normalize it when loading.
fn deserialize_search_sort<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<SearchSort, D::Error> {
    Ok(match SearchSort::deserialize(deserializer)? {
        SearchSort::Recent => SearchSort::Modified,
        sort => sort,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Start {
    pub show_account: bool,
}
impl Default for Start {
    fn default() -> Self {
        Self { show_account: true }
    }
}

/// The keys the config root knows.
const ROOT_KEYS: [&str; 5] = ["theme", "taskbar", "grids", "search", "start"];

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

    /// Parse config text the way the shell wants it: see [`Config::load_checked`].
    pub fn load_lenient(text: &str) -> Config {
        Config::load_checked(text).0
    }

    /// Parse leniently, section by section, and report whether nothing was dropped.
    ///
    /// BOM is stripped. `theme`, `taskbar` and `search` are read key by key: a key
    /// whose value does not fit is dropped and takes its default, the rest is kept.
    /// Each grid is read on its own: a bad slot is dropped from its grid (a group
    /// keeps its good items), and a bad grid scalar takes its default, and a grid with no slots list is dropped.
    /// Unparseable text or a non-object root gives the defaults. The bool is true
    /// only when nothing was lost: no value dropped or defaulted, none changed by
    /// [`Config::sanitized`], and no key the schema does not know at the root, in a section, grid or slot.
    pub fn load_checked(text: &str) -> (Config, bool) {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let Ok(serde_json::Value::Object(root)) = serde_json::from_str::<serde_json::Value>(text) else {
            return (Config::default(), false);
        };
        // A misspelt root key (`thme`, `Grids`) would be deleted by the next save.
        let mut clean = root.keys().all(|k| ROOT_KEYS.contains(&k.as_str()));
        let theme = lenient_section::<Theme>(root.get("theme"), &mut clean);
        let mut taskbar = lenient_section::<Taskbar>(root.get("taskbar"), &mut clean);
        if let Some(status) = root.get("taskbar").and_then(|v| v.get("status")).and_then(|v| v.as_object()) {
            let mut toggle = |key: &str| {
                status.get(key).is_none_or(|value| {
                    if let Some(value) = value.as_bool() {
                        value
                    } else {
                        clean = false;
                        true
                    }
                })
            };
            taskbar.status = Status {
                volume: toggle("volume"),
                network: toggle("network"),
                battery: toggle("battery"),
                notifications: toggle("notifications"),
            };
        }
        let search = lenient_section::<Search>(root.get("search"), &mut clean);
        let start = lenient_section::<Start>(root.get("start"), &mut clean);
        let grids = lenient_grids(root.get("grids"), &mut clean);
        let cfg = Config { theme, taskbar, grids, search, start };
        let sane = cfg.clone().sanitized();
        clean &= sane == cfg;
        (sane, clean)
    }
}

/// Read one section key by key over the type's defaults. A missing section is
/// clean (all defaults); a non-object value is not.
fn lenient_section<T>(value: Option<&serde_json::Value>, clean: &mut bool) -> T
where
    T: Default + Serialize + serde::de::DeserializeOwned,
{
    use serde_json::Value;
    let Some(value) = value else { return T::default() };
    let Value::Object(given) = value else {
        *clean = false;
        return T::default();
    };
    let Ok(Value::Object(mut merged)) = serde_json::to_value(T::default()) else {
        return T::default();
    };
    if strict::has_unknown_keys(value, &Value::Object(merged.clone())) {
        *clean = false;
    }
    for (k, v) in given {
        let mut trial = merged.clone();
        trial.insert(k.clone(), v.clone());
        if serde_json::from_value::<T>(Value::Object(trial.clone())).is_ok() {
            merged = trial;
        } else {
            *clean = false;
        }
    }
    serde_json::from_value(Value::Object(merged)).unwrap_or_default()
}

fn lenient_grids(value: Option<&serde_json::Value>, clean: &mut bool) -> Vec<Grid> {
    use serde_json::Value;
    let Some(value) = value else { return vec![] };
    let Value::Array(items) = value else {
        *clean = false;
        return vec![];
    };
    let mut out = Vec::new();
    for item in items {
        if strict::grid_has_unknown_keys(item) {
            *clean = false;
        }
        if let Ok(g) = serde_json::from_value::<Grid>(item.clone()) {
            out.push(g);
            continue;
        }
        *clean = false;
        out.extend(lenient_grid(item));
    }
    out
}

/// Read a grid whose strict parse failed: keep every slot that parses (and the good
/// items of a group) and default any scalar field that does not fit. A grid without
/// a `slots` array is dropped.
fn lenient_grid(item: &serde_json::Value) -> Option<Grid> {
    let obj = item.as_object()?;
    let slots: Vec<Slot> = obj.get("slots")?.as_array()?.iter().filter_map(lenient_slot).collect();
    fn field<T: serde::de::DeserializeOwned>(o: &serde_json::Map<String, serde_json::Value>, k: &str) -> Option<T> {
        o.get(k).and_then(|v| serde_json::from_value(v.clone()).ok())
    }
    Some(Grid {
        name: field(obj, "name").unwrap_or_else(|| "Grid".to_string()),
        placement: field(obj, "placement").unwrap_or(Placement::InTaskbar),
        columns: field(obj, "columns").unwrap_or_else(|| slots.len().clamp(1, 255) as u8),
        rows: field(obj, "rows").unwrap_or(1),
        slots,
    })
}

/// A slot, or for a group the group with only its readable items. None if unreadable.
fn lenient_slot(v: &serde_json::Value) -> Option<Slot> {
    if let Ok(s) = serde_json::from_value::<Slot>(v.clone()) {
        return Some(s);
    }
    let obj = v.as_object()?;
    if obj.get("kind")?.as_str()? != "group" {
        return None;
    }
    let label = obj.get("label")?.as_str()?.to_string();
    let items = obj.get("items")?.as_array()?.iter().filter_map(lenient_slot).collect();
    Some(Slot::Group { label, items })
}

/// Decode the bytes of a config file to text: UTF-8 (BOM stripped) or UTF-16 LE with a
/// BOM (what PowerShell 5 `Out-File` writes). None when the bytes are neither.
pub fn decode_config_bytes(bytes: &[u8]) -> Option<String> {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        if rest.len() % 2 != 0 {
            return None;
        }
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        return String::from_utf16(&units).ok();
    }
    let text = std::str::from_utf8(bytes).ok()?;
    Some(text.strip_prefix('\u{feff}').unwrap_or(text).to_string())
}

/// True when the bytes are UTF-16 (readable, but the next save should rewrite them as UTF-8).
pub fn is_utf16_config(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xFE])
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
    fn status_defaults_recovery_and_roundtrip() {
        for text in ["{}", r#"{"taskbar":{"status":{}}}"#, OLD] {
            let (config, clean) = Config::load_checked(text);
            assert!(clean);
            assert_eq!(config.taskbar.status, Status::default());
        }
        for key in ["volume", "network", "battery", "notifications"] {
            let mut status =
                serde_json::json!({"volume": false, "network": false, "battery": false, "notifications": false});
            status[key] = serde_json::json!("bad");
            let text = serde_json::json!({"taskbar": {"status": status}}).to_string();
            let (config, clean) = Config::load_checked(&text);
            assert!(!clean);
            let result = serde_json::to_value(config.taskbar.status).unwrap();
            for sibling in ["volume", "network", "battery", "notifications"] {
                assert_eq!(result[sibling], sibling == key, "bad {key}, sibling {sibling}");
            }
        }
        let (config, clean) = Config::load_checked(r#"{"taskbar":{"status":{"volume":false,"extra":true}}}"#);
        assert!(!clean);
        assert!(!config.taskbar.status.volume);
        assert!(config.taskbar.status.network);
        let (roundtrip, clean) = Config::load_checked(&config.to_json().unwrap());
        assert!(clean);
        assert_eq!(roundtrip, config);
    }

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
                ..Theme::default()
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
                button_style: ButtonStyle::Classic,
                label_width: 200,
                show_start: false,
                start_icon: StartIcon::Split,
                show_clock: false,
                clock: Clock { hour24: false, show_date: false },
                status: Status { volume: false, ..Status::default() },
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
        assert_eq!(c.taskbar.start_icon, StartIcon::HiddenT);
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

    #[test]
    fn bad_theme_mode_keeps_rest() {
        let t = r##"{"theme":{"mode":"auto","accent":"#112233"},"grids":[{"name":"g","placement":"in_taskbar","columns":1,"rows":1,"slots":[]}]}"##;
        let (c, clean) = Config::load_checked(t);
        assert!(!clean);
        assert_eq!(c.theme.mode, ThemeMode::System);
        assert_eq!(c.theme.accent, "#112233");
        assert_eq!(c.grids.len(), 1);
    }

    #[test]
    fn overflowing_radius_keeps_other_theme_fields() {
        let (c, clean) = Config::load_checked(r##"{"theme":{"corner_radius":300,"opacity":50,"mode":"light"}}"##);
        assert!(!clean);
        assert_eq!((c.theme.corner_radius, c.theme.opacity, c.theme.mode), (4, 50, ThemeMode::Light));
    }

    #[test]
    fn start_icon_names_and_unknown_value() {
        let known = [StartIcon::Windows, StartIcon::HiddenT, StartIcon::Cube, StartIcon::Split];
        let names = known.iter().map(|i| serde_json::to_string(i).unwrap()).collect::<Vec<_>>();
        assert_eq!(names, [r#""windows""#, r#""hidden_t""#, r#""cube""#, r#""split""#]);
        for (icon, raw) in known.iter().zip(&names) {
            let parsed: StartIcon = serde_json::from_str(raw).unwrap();
            assert_eq!(&parsed, icon);
            assert_eq!(parsed.resolved(), icon);
        }

        // Missing field defaults to HiddenT cleanly.
        let (missing, clean) = Config::load_checked(r#"{"taskbar":{"icon_size":40}}"#);
        assert!(clean);
        assert_eq!(missing.taskbar.start_icon, StartIcon::HiddenT);

        // Unknown string is preserved through load/save and does not mark the file unclean.
        let (c, clean) = Config::load_checked(r#"{"taskbar":{"start_icon":"star","icon_size":40}}"#);
        assert!(clean);
        assert_eq!(c.taskbar.start_icon, StartIcon::Other("star".into()));
        assert_eq!(c.taskbar.start_icon.resolved(), &StartIcon::HiddenT);
        assert_eq!(c.taskbar.icon_size, 40);
        let serialized = c.to_json().unwrap();
        let (roundtrip, rt_clean) = Config::load_checked(&serialized);
        assert!(rt_clean);
        assert_eq!(roundtrip.taskbar.start_icon, StartIcon::Other("star".into()));

        // A non-string value is still rejected as unclean and falls back to HiddenT.
        let (bad, bad_clean) = Config::load_checked(r#"{"taskbar":{"start_icon":123,"icon_size":40}}"#);
        assert!(!bad_clean);
        assert_eq!((bad.taskbar.start_icon, bad.taskbar.icon_size), (StartIcon::HiddenT, 40));
    }

    #[test]
    fn bad_taskbar_field_keeps_others() {
        let (c, clean) = Config::load_checked(r#"{"taskbar":{"position":"middle","icon_size":40}}"#);
        assert!(!clean);
        assert_eq!((c.taskbar.position, c.taskbar.icon_size), (Edge::Bottom, 40));
    }

    #[test]
    fn unknown_slot_kind_drops_only_that_slot() {
        let t = r#"{"grids":[
            {"name":"a","placement":"in_taskbar","columns":2,"rows":1,"slots":[{"kind":"widget"},{"kind":"empty"}]},
            {"name":"b","placement":"in_taskbar","columns":1,"rows":1,"slots":[]}]}"#;
        let (c, clean) = Config::load_checked(t);
        assert!(!clean);
        assert_eq!(c.grids.len(), 2);
        assert_eq!(c.grids[0].slots, vec![Slot::Empty]);
    }

    #[test]
    fn unrecoverable_grid_is_dropped_alone() {
        let t = r#"{"grids":[{"name":"x"},{"name":"b","placement":"in_taskbar","columns":1,"rows":1,"slots":[]}]}"#;
        let (c, clean) = Config::load_checked(t);
        assert!(!clean);
        assert_eq!(c.grids.len(), 1);
        assert_eq!(c.grids[0].name, "b");
    }

    #[test]
    fn strict_file_is_clean() {
        let (c, clean) = Config::load_checked(OLD);
        assert!(clean);
        assert_eq!(c.grids.len(), 1);
        assert!(Config::load_checked(&Config::default().to_json().unwrap()).1);
    }

    #[test]
    fn empty_object_is_clean_default() {
        let (c, clean) = Config::load_checked("{}");
        assert!(clean);
        assert_eq!(c, Config::default());
    }

    #[test]
    fn garbage_is_unclean_default() {
        assert_eq!(Config::load_checked("{ nope"), (Config::default(), false));
        assert!(!Config::load_checked("[]").1);
    }

    #[test]
    fn app_written_file_is_clean() {
        let mut c = Config::default();
        c.theme.background = Some("#010203".into());
        c.theme.foreground = None;
        c.taskbar.icon_size = 64;
        c.grids.push(Grid {
            name: "g".into(),
            placement: Placement::StartMenu,
            columns: 3,
            rows: 2,
            slots: vec![
                Slot::Empty,
                Slot::App { path: "a".into(), label: None },
                Slot::Folder { path: "f".into(), label: Some("F".into()), open: FolderOpen::default() },
                Slot::Group {
                    label: "G".into(),
                    items: vec![Slot::Empty, Slot::App { path: "b".into(), label: None }],
                },
            ],
        });
        let json = c.to_json().unwrap();
        assert!(json.contains("null"), "null overrides are written");
        let (back, clean) = Config::load_checked(&json);
        assert!(clean);
        assert_eq!(back, c);
    }

    #[test]
    fn unknown_keys_and_changed_values_are_unclean() {
        let cases = [
            r#"{"thme":{"opacity":50}}"#,
            r#"{"Grids":[]}"#,
            r#"{"taskbar":{"icon_sizee":40}}"#,
            r#"{"theme":{"colour":"red"}}"#,
            r#"{"search":{"enable":false}}"#,
            r#"{"taskbar":{"clock":{"hour12":true}}}"#,
            r#"{"taskbar":{"icon_size":200}}"#,
            r##"{"theme":{"accent":"nope"}}"##,
            r#"{"theme":{"opacity":5}}"#,
            r#"{"grids":[{"name":"g","placement":"in_taskbar","columns":1,"rows":1,"slots":[],"color":1}]}"#,
            r#"{"grids":[{"name":"g","placement":"in_taskbar","columns":1,"rows":1,"slots":[{"kind":"app","path":"a","lable":"x"}]}]}"#,
            r#"{"grids":[{"name":"g","placement":"in_taskbar","columns":1,"rows":1,"slots":[{"kind":"group","label":"G","items":[{"kind":"empty","x":1}]}]}]}"#,
        ];
        for t in cases {
            assert!(!Config::load_checked(t).1, "{t} should be unclean");
        }
        assert!(Config::load_checked(r#"{"taskbar":{"icon_size":64,"clock":{"hour24":false}}}"#).1);
    }

    #[test]
    fn decode_bytes() {
        assert_eq!(decode_config_bytes(b"{}").as_deref(), Some("{}"));
        assert_eq!(decode_config_bytes(b"\xEF\xBB\xBF{}").as_deref(), Some("{}"));
        let mut u = vec![0xFF, 0xFE];
        u.extend("{\"a\":\"\u{e9}\"}".encode_utf16().flat_map(|c| c.to_le_bytes()));
        assert_eq!(decode_config_bytes(&u).as_deref(), Some("{\"a\":\"\u{e9}\"}"));
        assert!(is_utf16_config(&u) && !is_utf16_config(b"{}"));
        assert_eq!(decode_config_bytes(b"{\"p\":\"caf\xE9\"}"), None);
        assert_eq!(decode_config_bytes(&[0xFF, 0xFE, 0x41]), None);
    }

    #[test]
    fn group_keeps_good_items() {
        let t = r#"{"grids":[{"name":"g","placement":"in_taskbar","columns":1,"rows":1,"slots":[
            {"kind":"group","label":"G","items":[{"kind":"widget"},{"kind":"empty"},
              {"kind":"group","label":"in","items":[{"kind":"x"},{"kind":"empty"}]}]}]}]}"#;
        let (c, clean) = Config::load_checked(t);
        assert!(!clean);
        let inner = Slot::Group { label: "in".into(), items: vec![Slot::Empty] };
        assert_eq!(c.grids[0].slots, vec![Slot::Group { label: "G".into(), items: vec![Slot::Empty, inner] }]);
    }

    #[test]
    fn bad_grid_scalar_keeps_slots() {
        let t = r#"{"grids":[{"name":7,"placement":"nowhere","columns":300,"rows":1,
            "slots":[{"kind":"empty"},{"kind":"empty"}]}]}"#;
        let (c, clean) = Config::load_checked(t);
        assert!(!clean);
        let g = &c.grids[0];
        assert_eq!((g.name.as_str(), g.placement, g.columns, g.rows), ("Grid", Placement::InTaskbar, 2, 1));
        assert_eq!(g.slots.len(), 2);
    }
}

#[cfg(test)]
mod legacy_sort_test {
    #[test]
    fn recent_loads_as_modified() {
        let search: super::Search = serde_json::from_str(r#"{"sort":"recent"}"#).unwrap();
        assert_eq!(search.sort, super::SearchSort::Modified);
    }
}
