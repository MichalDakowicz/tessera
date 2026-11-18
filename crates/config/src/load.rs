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
}

impl Opened {
    fn plain(cfg: Config) -> Self {
        Self { cfg, warning: None, save: SaveState::Allowed, dirty: false }
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn open(p: &Path) -> Opened {
    match load_file(p) {
        Loaded::Missing => Opened::plain(Config::default()),
        Loaded::Parsed { cfg, clean: true, utf16: false, .. } => Opened::plain(cfg),
        Loaded::Parsed { cfg, clean, bytes, .. } => match backup(p, &bytes) {
            Ok(b) => {
                let what = if clean {
                    "config.json was saved in another text format and has been converted."
                } else {
                    "Some values in config.json could not be read and were reset."
                };
                let warning = format!("{what} The original was saved as {}.", file_name(&b));
                Opened { cfg, warning: Some(warning), save: SaveState::Allowed, dirty: true }
            }
            Err(_) => Opened {
                cfg,
                warning: Some("config.json could not be backed up, so saving is off to keep it safe.".into()),
                save: SaveState::Blocked(Unblock::TryAgain),
                dirty: false,
            },
        },
        Loaded::Unreadable { bytes, .. } => {
            let mut warning = "config.json could not be read. Saving is off so it is not overwritten.".to_string();
            let saved = bytes.and_then(|b| backup(p, &b).ok());
            let save = match &saved {
                Some(b) => {
                    warning.push_str(&format!(" The original was saved as {}.", file_name(b)));
                    SaveState::Blocked(Unblock::StartFromDefaults)
                }
                None => SaveState::Blocked(Unblock::TryAgain),
            };
            Opened { cfg: Config::default(), warning: Some(warning), save, dirty: false }
        }
    }
}

/// Write `cfg` to `path` unless saving is blocked. True when the file was written.
pub fn save_to(path: &Path, cfg: &Config, state: SaveState) -> bool {
    state == SaveState::Allowed && tessera_core::write_atomic(path, cfg).is_ok()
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
        assert!(!save_to(&p, &o.cfg, o.save));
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
        assert!(w.starts_with("Some values in config.json could not be read and were reset."));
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
        assert!(!save_to(&p, &o.cfg, o.save));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn save_writes_only_when_allowed() {
        let d = dir("save");
        let p = d.join("config.json");
        let cfg = Config::default();
        assert!(!save_to(&p, &cfg, SaveState::Blocked(Unblock::TryAgain)));
        assert!(!save_to(&p, &cfg, SaveState::Blocked(Unblock::StartFromDefaults)));
        assert!(!p.exists());
        assert!(save_to(&p, &cfg, SaveState::Allowed));
        assert!(p.exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
