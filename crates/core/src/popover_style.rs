use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Configured popover style. Unknown names round-trip and resolve to Windows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PopoverStyle {
    #[default]
    Windows,
    Compact,
    Square,
    Soft,
    Other(String),
}

impl PopoverStyle {
    /// The value as written in `config.json`.
    pub fn name(&self) -> &str {
        match self {
            Self::Windows => "windows",
            Self::Compact => "compact",
            Self::Square => "square",
            Self::Soft => "soft",
            Self::Other(name) => name,
        }
    }
}

impl Serialize for PopoverStyle {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for PopoverStyle {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        Ok(match name.as_str() {
            "windows" => Self::Windows,
            "compact" => Self::Compact,
            "square" => Self::Square,
            "soft" => Self::Soft,
            _ => Self::Other(name),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::PopoverStyle;
    use crate::{def, Config, WINDOWS};
    use serde_json::{json, Value};

    #[test]
    fn missing_style_defaults_to_windows() {
        let text = r##"{"theme":{"mode":"dark","accent":"#112233"}}"##;
        let (config, clean) = Config::load_checked(text);
        assert!(clean);
        assert_eq!(Config::from_json(text).unwrap(), config);
        assert_eq!(config.theme.popover_style, PopoverStyle::Windows);
        assert_eq!(config.theme.accent, "#112233");
        assert_eq!(serde_json::to_value(&config).unwrap()["theme"]["popover_style"], "windows");
    }

    #[test]
    fn known_and_unknown_styles_round_trip_cleanly() {
        for (name, style) in [
            ("windows", PopoverStyle::Windows),
            ("compact", PopoverStyle::Compact),
            ("square", PopoverStyle::Square),
            ("soft", PopoverStyle::Soft),
            ("Future Style", PopoverStyle::Other("Future Style".into())),
        ] {
            let text = json!({
                "theme": { "popover_style": name, "accent": "#123456" },
                "start": { "show_account": false },
                "search": { "enabled": false },
            })
            .to_string();
            let (config, clean) = Config::load_checked(&text);
            assert!(clean, "{name}");
            assert_eq!(config.theme.popover_style, style);
            assert_eq!(config.theme.accent, "#123456");
            assert!(!config.start.show_account && !config.search.enabled);
            assert_eq!(Config::from_json(&text).unwrap(), config);

            let saved = config.to_json().unwrap();
            assert_eq!(serde_json::from_str::<Value>(&saved).unwrap()["theme"]["popover_style"], name);
            assert_eq!(Config::load_checked(&saved), (config, true));
        }
    }

    #[test]
    fn non_string_style_defaults_without_dropping_other_fields() {
        for value in [json!(null), json!(7), json!(true), json!([]), json!({})] {
            let text = json!({ "theme": { "popover_style": value, "accent": "#123456" } }).to_string();
            assert!(Config::from_json(&text).is_err());
            let (config, clean) = Config::load_checked(&text);
            assert!(!clean, "{value}");
            assert_eq!(config.theme.popover_style, PopoverStyle::Windows);
            assert_eq!(config.theme.accent, "#123456");
        }
    }

    #[test]
    fn unbuilt_and_unknown_styles_use_the_windows_definition() {
        for style in [PopoverStyle::Square, PopoverStyle::Soft, PopoverStyle::Other("glass".into())] {
            let resolved = def(&style);
            assert_eq!(resolved.metrics, WINDOWS.metrics, "{style:?}");
            assert_eq!(resolved.dark, WINDOWS.dark, "{style:?}");
            assert_eq!(resolved.light, WINDOWS.light, "{style:?}");
            assert_eq!(resolved.flags, WINDOWS.flags, "{style:?}");
        }
    }
}
