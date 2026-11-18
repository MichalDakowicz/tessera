//! Reading `config.json` for the settings app, without ever losing the user's file.

use std::io::ErrorKind;
use std::path::Path;

use tessera_core::Config;

/// What opening the config file gave.
pub struct Loaded {
    pub cfg: Config,
    /// Shown above the settings when something was off with the file.
    pub warning: Option<String>,
    /// Saving stays off until the user clicks the named button.
    pub blocked: Option<&'static str>,
    /// The cleaned config should be written once so the next launch is clean.
    pub dirty: bool,
}

impl Loaded {
    fn plain(cfg: Config) -> Self {
        Self { cfg, warning: None, blocked: None, dirty: false }
    }
}

/// Read `p`. A missing file gives the defaults. A readable file with dropped values (or
/// UTF-16 text) is copied to `config.json.bad` and, once that copy exists, cleaned on the
/// next save. A file that cannot be read or decoded is copied if possible and saving is
/// blocked until the user chooses to start from defaults.
pub fn load(p: &Path) -> Loaded {
    let bad = p.with_extension("json.bad");
    let bytes = match std::fs::read(p) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => return Loaded::plain(Config::default()),
        Err(e) => {
            let copied = std::fs::copy(p, &bad).is_ok();
            return unreadable(format!("config.json could not be read ({e})."), copied);
        }
    };
    let Some(text) = tessera_core::decode_config_bytes(&bytes) else {
        let copied = std::fs::write(&bad, &bytes).is_ok();
        return unreadable("config.json is not valid UTF-8 or UTF-16 text.".into(), copied);
    };
    let (cfg, clean) = Config::load_checked(&text);
    if clean && !tessera_core::is_utf16_config(&bytes) {
        return Loaded::plain(cfg);
    }
    if std::fs::write(&bad, &bytes).is_ok() {
        let warning = "config.json had values tessera could not read. A copy was saved as config.json.bad.";
        Loaded { cfg, warning: Some(warning.into()), blocked: None, dirty: true }
    } else {
        let warning = "config.json had values tessera could not read, and a copy could not be made. \
                       Saving is off so the file is not overwritten.";
        Loaded { cfg, warning: Some(warning.into()), blocked: Some("Save anyway"), dirty: false }
    }
}

fn unreadable(what: String, copied: bool) -> Loaded {
    let tail = if copied {
        "A copy was saved as config.json.bad. Saving is off until you start from defaults."
    } else {
        "A copy could not be made, so saving is off to keep the file safe."
    };
    Loaded {
        cfg: Config::default(),
        warning: Some(format!("{what} {tail}")),
        blocked: copied.then_some("Start from defaults"),
        dirty: false,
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
    fn missing_is_defaults() {
        let d = dir("missing");
        let l = load(&d.join("config.json"));
        assert!(l.warning.is_none() && l.blocked.is_none() && !l.dirty);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn undecodable_is_backed_up_and_blocked() {
        let d = dir("bytes");
        let p = d.join("config.json");
        std::fs::write(&p, b"{\"p\":\"caf\xE9\"}").unwrap();
        let l = load(&p);
        assert_eq!(l.blocked, Some("Start from defaults"));
        assert!(!l.dirty && l.warning.is_some());
        assert_eq!(std::fs::read(d.join("config.json.bad")).unwrap(), b"{\"p\":\"caf\xE9\"}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn failed_backup_blocks_without_button() {
        let d = dir("nocopy");
        let p = d.join("config.json");
        std::fs::write(&p, b"\xFF\xFFx").unwrap();
        std::fs::create_dir(d.join("config.json.bad")).unwrap();
        let l = load(&p);
        assert!(l.blocked.is_none() && l.cfg == Config::default());
        assert!(l.warning.unwrap().contains("could not be made"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn utf16_is_read_backed_up_and_rewritten() {
        let d = dir("utf16");
        let p = d.join("config.json");
        let mut b = vec![0xFF, 0xFE];
        b.extend(r#"{"taskbar":{"icon_size":40}}"#.encode_utf16().flat_map(|c| c.to_le_bytes()));
        std::fs::write(&p, &b).unwrap();
        let l = load(&p);
        assert_eq!(l.cfg.taskbar.icon_size, 40);
        assert!(l.dirty && l.blocked.is_none());
        assert_eq!(std::fs::read(d.join("config.json.bad")).unwrap(), b);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn unclean_without_backup_is_not_saved() {
        let d = dir("unclean");
        let p = d.join("config.json");
        std::fs::write(&p, r#"{"taskbar":{"position":"middle"}}"#).unwrap();
        std::fs::create_dir(d.join("config.json.bad")).unwrap();
        let l = load(&p);
        assert!(!l.dirty && l.blocked == Some("Save anyway"));
        assert!(l.warning.unwrap().contains("could not be made"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn unclean_with_backup_is_cleaned_once() {
        let d = dir("clean");
        let p = d.join("config.json");
        std::fs::write(&p, r#"{"taskbar":{"position":"middle"}}"#).unwrap();
        let l = load(&p);
        assert!(l.dirty && l.blocked.is_none());
        assert!(l.warning.unwrap().contains("copy was saved"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
