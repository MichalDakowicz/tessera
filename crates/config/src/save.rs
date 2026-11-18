//! Writing `config.json` from the settings app without overwriting what changed on disk
//! since it was last read or written (a hand edit, or the shell's pin edits).

use std::path::Path;

use tessera_core::{adopt_pinned, backup, load_file, write_atomic, Config, Loaded};

use crate::load::{blocked_unreadable, SaveState, Unblock};

/// What a save attempt did.
#[derive(Debug, PartialEq)]
pub enum Saved {
    /// Written. `disk` is what is on disk now; `kept_pins` when the taskbar's pins from the
    /// file replaced the in-memory ones.
    Done { disk: Vec<u8>, kept_pins: bool },
    /// Nothing was written and saving was already off.
    Off,
    /// The file on disk became unreadable (or could not be backed up): saving is now off.
    Blocked { warning: String, save: SaveState, disk: Option<Vec<u8>> },
    /// The write itself failed.
    Failed(String),
}

/// Write `cfg` unless saving is blocked. `disk` is the file as last read or written (None:
/// it was missing). If the file differs from that, it is read again first: a readable file
/// keeps its taskbar-pinned grid (adopted into `cfg`) and is backed up when it needs
/// cleaning; an unreadable one is backed up and left alone.
pub fn save_to(path: &Path, cfg: &mut Config, state: SaveState, disk: Option<&[u8]>) -> Saved {
    if state != SaveState::Allowed {
        return Saved::Off;
    }
    let mut kept_pins = false;
    match load_file(path) {
        Loaded::Missing => {}
        Loaded::Parsed { bytes, .. } if Some(bytes.as_slice()) == disk => {}
        Loaded::Parsed { cfg: theirs, clean, utf16, bytes } => {
            if (!clean || utf16) && backup(path, &bytes).is_err() {
                let warning = "config.json changed and could not be backed up, so saving is off to keep it safe.";
                return Saved::Blocked {
                    warning: warning.into(),
                    save: SaveState::Blocked(Unblock::TryAgain),
                    disk: Some(bytes),
                };
            }
            let before = cfg.clone();
            adopt_pinned(cfg, &theirs);
            kept_pins = *cfg != before;
        }
        Loaded::Unreadable { bytes, .. } => {
            let (warning, save) = blocked_unreadable(path, bytes.as_deref());
            return Saved::Blocked { warning, save, disk: bytes };
        }
    }
    match write_atomic(path, cfg) {
        Ok(()) => Saved::Done { disk: cfg.to_json().unwrap_or_default().into_bytes(), kept_pins },
        Err(e) => Saved::Failed(e.to_string()),
    }
}

/// Whether the file is still exactly what was backed up when saving was blocked.
pub fn unchanged_on_disk(path: &Path, disk: Option<&[u8]>) -> bool {
    match std::fs::read(path) {
        Ok(b) => Some(b.as_slice()) == disk,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound && disk.is_none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load::open;
    use tessera_core::{Grid, Placement, Slot, PINNED_GRID};

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("tessera-save-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn pinned(path: &str) -> Grid {
        Grid {
            name: PINNED_GRID.into(),
            placement: Placement::InTaskbar,
            columns: 1,
            rows: 1,
            slots: vec![Slot::App { path: path.into(), label: None }],
        }
    }

    #[test]
    fn blocked_or_unchanged_file() {
        let d = dir("plain");
        let p = d.join("config.json");
        let mut cfg = Config::default();
        assert_eq!(save_to(&p, &mut cfg, SaveState::Blocked(Unblock::TryAgain), None), Saved::Off);
        assert!(!p.exists());
        let Saved::Done { disk, kept_pins } = save_to(&p, &mut cfg, SaveState::Allowed, None) else { panic!() };
        assert!(!kept_pins);
        assert_eq!(std::fs::read(&p).unwrap(), disk);
        // Our own last write is the remembered state, so the next save goes straight through.
        assert!(matches!(save_to(&p, &mut cfg, SaveState::Allowed, Some(&disk)), Saved::Done { .. }));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn broken_external_edit_is_not_overwritten() {
        let d = dir("broken");
        let p = d.join("config.json");
        std::fs::write(&p, "{}").unwrap();
        let o = open(&p);
        let mut cfg = o.cfg;
        std::fs::write(&p, "{ bad").unwrap();
        let r = save_to(&p, &mut cfg, o.save, o.disk.as_deref());
        let Saved::Blocked { save, disk, warning } = r else { panic!("{r:?}") };
        assert_eq!(save, SaveState::Blocked(Unblock::StartFromDefaults));
        assert_eq!(disk.as_deref(), Some(&b"{ bad"[..]));
        assert!(warning.contains("config.json.bad"));
        assert_eq!(std::fs::read(&p).unwrap(), b"{ bad");
        assert_eq!(std::fs::read(d.join("config.json.bad")).unwrap(), b"{ bad");
        assert!(unchanged_on_disk(&p, disk.as_deref()));
        std::fs::write(&p, "{}").unwrap();
        assert!(!unchanged_on_disk(&p, disk.as_deref()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn external_pin_change_is_kept_with_in_memory_theme() {
        let d = dir("pins");
        let p = d.join("config.json");
        let start = Config { grids: vec![pinned("a")], ..Config::default() };
        write_atomic(&p, &start).unwrap();
        let o = open(&p);
        let mut cfg = o.cfg;
        cfg.theme.corner_radius = 12;
        // The shell pins another app while settings is open.
        let mut theirs = start.clone();
        theirs.grids[0].slots.push(Slot::App { path: "b".into(), label: None });
        write_atomic(&p, &theirs).unwrap();
        let r = save_to(&p, &mut cfg, o.save, o.disk.as_deref());
        assert!(matches!(r, Saved::Done { kept_pins: true, .. }), "{r:?}");
        let Loaded::Parsed { cfg: on_disk, clean, .. } = load_file(&p) else { panic!() };
        assert!(clean);
        assert_eq!(on_disk.grids[0].slots.len(), 2);
        assert_eq!(on_disk.theme.corner_radius, 12);
        assert_eq!(cfg.grids[0].slots.len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn unclean_external_edit_is_backed_up_first() {
        let d = dir("unclean");
        let p = d.join("config.json");
        std::fs::write(&p, "{}").unwrap();
        let o = open(&p);
        let mut cfg = o.cfg;
        std::fs::write(&p, r#"{"taskbar":{"icon_sizee":40}}"#).unwrap();
        assert!(matches!(save_to(&p, &mut cfg, o.save, o.disk.as_deref()), Saved::Done { .. }));
        assert!(d.join("config.json.bad").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
