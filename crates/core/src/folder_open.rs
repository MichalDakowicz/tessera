use serde::de::{Error, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserializer, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderOpen {
    #[default]
    Explorer,
    Contents,
}

impl FolderOpen {
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::Explorer
    }
}

pub(crate) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<FolderOpen, D::Error> {
    // The checked loader flags invalid values in strict.rs before this fallback.
    deserializer.deserialize_any(FolderOpenVisitor)
}

struct FolderOpenVisitor;

impl<'de> Visitor<'de> for FolderOpenVisitor {
    type Value = FolderOpen;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a folder open mode")
    }

    fn visit_str<E: Error>(self, value: &str) -> Result<FolderOpen, E> {
        Ok(if value == "contents" { FolderOpen::Contents } else { FolderOpen::Explorer })
    }

    fn visit_bool<E: Error>(self, _: bool) -> Result<FolderOpen, E> {
        Ok(FolderOpen::Explorer)
    }

    fn visit_i64<E: Error>(self, _: i64) -> Result<FolderOpen, E> {
        Ok(FolderOpen::Explorer)
    }

    fn visit_u64<E: Error>(self, _: u64) -> Result<FolderOpen, E> {
        Ok(FolderOpen::Explorer)
    }

    fn visit_f64<E: Error>(self, _: f64) -> Result<FolderOpen, E> {
        Ok(FolderOpen::Explorer)
    }

    fn visit_unit<E: Error>(self) -> Result<FolderOpen, E> {
        Ok(FolderOpen::Explorer)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<FolderOpen, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(FolderOpen::Explorer)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<FolderOpen, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(FolderOpen::Explorer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, Slot};

    const OLD_FOLDER: &str = r#"{"kind":"folder","path":"p","label":null}"#;

    fn load_slot(json: &str) -> (Slot, bool) {
        let text =
            format!(r#"{{"grids":[{{"name":"g","placement":"in_taskbar","columns":1,"rows":1,"slots":[{json}]}}]}}"#);
        let (mut config, clean) = Config::load_checked(&text);
        (config.grids.remove(0).slots.remove(0), clean)
    }

    #[test]
    fn explorer_is_omitted_when_rewriting() {
        for json in [OLD_FOLDER, r#"{"kind":"folder","path":"p","label":null,"open":"explorer"}"#] {
            let (slot, clean) = load_slot(json);
            assert!(clean);
            assert!(matches!(slot, Slot::Folder { open: FolderOpen::Explorer, .. }));
            assert_eq!(serde_json::to_string(&slot).unwrap(), OLD_FOLDER);
        }
    }

    #[test]
    fn invalid_modes_keep_the_folder_and_mark_the_config_unclean() {
        let (expected, _) = load_slot(OLD_FOLDER);
        for raw in
            [r#""future""#, "42", "-42", "0.5", "true", "null", "{}", r#"{"contents":null}"#, r#"["contents",{}]"#]
        {
            let json = format!(r#"{{"kind":"folder","path":"p","label":null,"open":{raw}}}"#);
            assert_eq!(serde_json::from_str::<Slot>(&json).unwrap(), expected, "{raw}");
            assert_eq!(load_slot(&json), (expected.clone(), false), "{raw}");
        }
    }

    #[test]
    fn app_ignores_open_and_marks_the_config_unclean() {
        let json = r#"{"kind":"app","path":"a","label":null,"open":"contents"}"#;
        assert_eq!(load_slot(json), (Slot::App { path: "a".into(), label: None }, false));
    }

    #[test]
    fn contents_round_trips_for_folders_in_groups() {
        let json =
            r#"{"kind":"group","label":"G","items":[{"kind":"folder","path":"p","label":null,"open":"contents"}]}"#;
        let (slot, clean) = load_slot(json);
        assert!(clean);
        assert!(matches!(
            &slot,
            Slot::Group { items, .. } if matches!(items.as_slice(), [Slot::Folder { open: FolderOpen::Contents, .. }])
        ));
        assert_eq!(serde_json::to_string(&slot).unwrap(), json);

        let invalid = json.replace(r#""open":"contents""#, r#""open":{"contents":null}"#);
        let (slot, clean) = load_slot(&invalid);
        assert!(!clean);
        assert_eq!(
            serde_json::to_string(&slot).unwrap(),
            format!(r#"{{"kind":"group","label":"G","items":[{OLD_FOLDER}]}}"#)
        );
    }
}
