//! Opening `config.json` for the settings app, without ever losing the user's file.
//!
//! Follows the shared rule in `tessera_core::file`; [`SaveState`] is the explicit gate
//! every save path goes through.

use std::path::Path;

use tessera_core::{backup, load_file, Config, Loaded};

/// What the user can do about a blocked save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unblock {
    /// Only re-reading the file can help (backup failed, or the file is locked).
    TryAgain,
    /// The original is backed up, so the user may also discard it and start over.
    StartFromDefaults,
}

/// Whether anything may be written to `config.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveState {
    Allowed,
    Blocked(Unblock),
}

/// What opening the config file gave.
pub struct Opened {
    pub cfg: Config,
    /// Shown above the settings when something was off with the file.
    pub warning: Option<String>,
    pub save: SaveState,
    /// The cleaned config should be written once so the next launch is clean.
    pub dirty: bool,
    /// The file's bytes as read (None: it did not exist). Saves compare against this.
    pub disk: Option<Vec<u8>>,
}

impl Opened {
    fn plain(cfg: Config, disk: Option<Vec<u8>>) -> Self {
        Self { cfg, warning: None, save: SaveState::Allowed, dirty: false, disk }
    }
}

pub(crate) fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Back up an unreadable file and say saving is off. With the copy made the user may also
/// start from defaults; without bytes (locked) or a copy, only retrying can help.
pub(crate) fn blocked_unreadable(p: &Path, bytes: Option<&[u8]>) -> (String, SaveState) {
    let mut warning = "config.json could not be read. Saving is off so it is not overwritten.".to_string();
    match bytes.and_then(|b| backup(p, b).ok()) {
        Some(b) => {
            warning.push_str(&format!(" The original was saved as {}.", file_name(&b)));
            (warning, SaveState::Blocked(Unblock::StartFromDefaults))
        }
        None => (warning, SaveState::Blocked(Unblock::TryAgain)),
    }
}

/// What to tell the user after a file that needed cleaning (`clean` false) or converting
/// (UTF-16) was backed up as `backup`.
pub(crate) fn cleaned_warning(clean: bool, backup: &Path) -> String {
    let what = if clean {
        "config.json was saved in another text format and has been converted."
    } else {
        "Some values in config.json could not be read, were out of range or not recognised, and were reset."
    };
    format!("{what} The original was saved as {}.", file_name(backup))
}

pub fn open(p: &Path) -> Opened {
    match load_file(p) {
        Loaded::Missing => Opened::plain(Config::default(), None),
        Loaded::Parsed { cfg, clean: true, utf16: false, bytes } => Opened::plain(cfg, Some(bytes)),
        Loaded::Parsed { cfg, clean, bytes, .. } => match backup(p, &bytes) {
            Ok(b) => {
                let warning = cleaned_warning(clean, &b);
                Opened { cfg, warning: Some(warning), save: SaveState::Allowed, dirty: true, disk: Some(bytes) }
            }
            Err(_) => Opened {
                cfg,
                warning: Some("config.json could not be backed up, so saving is off to keep it safe.".into()),
                save: SaveState::Blocked(Unblock::TryAgain),
                dirty: false,
                disk: Some(bytes),
            },
        },
        Loaded::Unreadable { bytes, .. } => {
            let (warning, save) = blocked_unreadable(p, bytes.as_deref());
            Opened { cfg: Config::default(), warning: Some(warning), save, dirty: false, disk: bytes }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("tessera-load-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn missing_is_normal() {
        let d = dir("missing");
        let o = open(&d.join("config.json"));
        assert!(o.warning.is_none() && o.save == SaveState::Allowed && !o.dirty);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn syntax_error_is_backed_up_and_blocked_with_defaults_option() {
        let d = dir("syntax");
        let p = d.join("config.json");
        std::fs::write(&p, b"{\"a\":1,}").unwrap();
        let o = open(&p);
        assert_eq!(o.save, SaveState::Blocked(Unblock::StartFromDefaults));
        assert!(!o.dirty);
        assert!(o.warning.unwrap().contains("config.json.bad"));
        assert_eq!(std::fs::read(d.join("config.json.bad")).unwrap(), b"{\"a\":1,}");
        assert_eq!(std::fs::read(&p).unwrap(), b"{\"a\":1,}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn unreadable_without_bytes_offers_only_retry() {
        let d = dir("locked");
        let p = d.join("config.json");
        std::fs::create_dir(&p).unwrap();
        let o = open(&p);
        assert_eq!(o.save, SaveState::Blocked(Unblock::TryAgain));
        assert!(!o.warning.unwrap().contains("original was saved"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn unclean_is_backed_up_and_cleaned_once() {
        let d = dir("unclean");
        let p = d.join("config.json");
        std::fs::write(&p, r#"{"taskbar":{"position":"middle"}}"#).unwrap();
        let o = open(&p);
        assert!(o.dirty && o.save == SaveState::Allowed);
        let w = o.warning.unwrap();
        assert!(w.starts_with("Some values in config.json could not be read"));
        assert!(w.ends_with("config.json.bad."));
        // A different later copy goes to the next free name.
        std::fs::write(&p, r#"{"taskbar":{"position":"nowhere"}}"#).unwrap();
        let o = open(&p);
        assert!(o.warning.unwrap().ends_with("config.json.bad.1."));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn utf16_is_converted_with_its_own_wording() {
        let d = dir("utf16");
        let p = d.join("config.json");
        let mut b = vec![0xFF, 0xFE];
        b.extend(r#"{"taskbar":{"icon_size":40}}"#.encode_utf16().flat_map(|c| c.to_le_bytes()));
        std::fs::write(&p, &b).unwrap();
        let o = open(&p);
        assert_eq!(o.cfg.taskbar.icon_size, 40);
        assert!(o.dirty && o.save == SaveState::Allowed);
        assert!(o.warning.unwrap().contains("another text format"));
        assert_eq!(std::fs::read(d.join("config.json.bad")).unwrap(), b);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn unknown_start_icon_opens_clean_without_backup_or_dirty() {
        let d = dir("unknown-start-icon");
        let p = d.join("config.json");
        std::fs::write(&p, r#"{"taskbar":{"start_icon":"star"}}"#).unwrap();
        let o = open(&p);
        assert!(o.warning.is_none());
        assert_eq!(o.save, SaveState::Allowed);
        assert!(!o.dirty);
        assert!(!d.join("config.json.bad").exists());
        assert_eq!(o.cfg.taskbar.start_icon, tessera_core::StartIcon::Other("star".into()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn failed_backup_blocks_with_retry_only() {
        let d = dir("nocopy");
        let p = d.join("config.json");
        std::fs::write(&p, r#"{"taskbar":{"position":"middle"}}"#).unwrap();
        std::fs::create_dir(d.join("config.json.bad")).unwrap();
        for n in 1..1000 {
            std::fs::create_dir(d.join(format!("config.json.bad.{n}"))).unwrap();
        }
        let o = open(&p);
        assert_eq!(o.save, SaveState::Blocked(Unblock::TryAgain));
        assert!(!o.dirty);
        assert!(o.warning.unwrap().contains("could not be backed up"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
