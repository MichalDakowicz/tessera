//! Writing `config.json` from the settings app without overwriting what changed on disk
//! since it was last read or written (a hand edit, or the shell's pin edits): see `merge`.

use std::path::{Path, PathBuf};

use tessera_core::{backup, load_file, write_atomic_if, Config, Expect, Loaded};

use crate::load::{blocked_unreadable, cleaned_warning, file_name, SaveState, Unblock};
use crate::merge::{conflict_message, merge, parse_base, taken_message};

/// What a save did besides writing.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    /// Parts of the file that were changed outside settings and kept.
    pub taken: Vec<&'static str>,
    /// Both sides changed the same thing; the other side's file was saved here.
    pub conflict: Option<PathBuf>,
    /// The file needed cleaning or converting and was saved here first (`clean` false: values
    /// were reset; true: only the text format changed).
    pub cleaned: Option<(PathBuf, bool)>,
}

impl Outcome {
    /// (warning, weak note) to show. A note that is None clears the old one.
    pub fn messages(&self) -> (Option<String>, Option<String>) {
        if let Some(b) = &self.conflict {
            return (Some(conflict_message(&file_name(b))), None);
        }
        let warning = self.cleaned.as_ref().map(|(b, clean)| cleaned_warning(*clean, b));
        (warning, (!self.taken.is_empty()).then(|| taken_message(&self.taken)))
    }
}

/// What a save attempt did.
#[derive(Debug, PartialEq)]
pub enum Saved {
    /// Written (`cfg` is now the merged result). `disk` is what is on disk now.
    Done { disk: Vec<u8>, outcome: Outcome },
    /// Nothing was written and saving was already off.
    Off,
    /// The file on disk became unreadable (or could not be backed up): saving is now off.
    Blocked { warning: String, save: SaveState, disk: Option<Vec<u8>> },
    /// The write itself failed.
    Failed(String),
}

struct Plan {
    cfg: Config,
    /// The bytes the file must still have when it is replaced (None: no file).
    expect: Option<Vec<u8>>,
    outcome: Outcome,
}

fn blocked_backup(bytes: Vec<u8>) -> Saved {
    let warning = "config.json changed and could not be backed up, so saving is off to keep it safe.";
    Saved::Blocked { warning: warning.into(), save: SaveState::Blocked(Unblock::TryAgain), disk: Some(bytes) }
}

/// Decide what to write. A file that is still exactly `disk` (or missing when `disk` is
/// None) is written over as it is. Otherwise it is read again: a readable one is merged
/// with `mine` and backed up when it needs cleaning or when both sides changed the same
/// thing; an unreadable one is backed up and left alone.
fn plan(path: &Path, mine: &Config, disk: Option<&[u8]>) -> Result<Plan, Saved> {
    let direct = |expect: Option<Vec<u8>>| Plan { cfg: mine.clone(), expect, outcome: Outcome::default() };
    match std::fs::read(path) {
        Ok(b) if Some(b.as_slice()) == disk => return Ok(direct(Some(b))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && disk.is_none() => return Ok(direct(None)),
        _ => {}
    }
    match load_file(path) {
        // Deleted since it was read: write ours.
        Loaded::Missing => Ok(direct(None)),
        Loaded::Parsed { cfg: theirs, clean, utf16, bytes } => {
            let mut outcome = Outcome::default();
            if !clean || utf16 {
                match backup(path, &bytes) {
                    Ok(b) => outcome.cleaned = Some((b, clean)),
                    Err(_) => return Err(blocked_backup(bytes)),
                }
            }
            let m = merge(&parse_base(disk), mine, &theirs);
            if m.conflict {
                match backup(path, &bytes) {
                    Ok(b) => outcome.conflict = Some(b),
                    Err(_) => return Err(blocked_backup(bytes)),
                }
            }
            outcome.taken = m.taken;
            Ok(Plan { cfg: m.cfg, expect: Some(bytes), outcome })
        }
        Loaded::Unreadable { bytes, .. } => {
            let (warning, save) = blocked_unreadable(path, bytes.as_deref());
            Err(Saved::Blocked { warning, save, disk: bytes })
        }
    }
}

/// Write `cfg` unless saving is blocked. `disk` is the file as last read or written (None:
/// it was missing). On success `cfg` becomes what was written (merged with outside edits).
/// If the file changes between the decision and the replace, it is decided once more.
pub fn save_to(path: &Path, cfg: &mut Config, state: SaveState, disk: Option<&[u8]>) -> Saved {
    if state != SaveState::Allowed {
        return Saved::Off;
    }
    for _ in 0..2 {
        let plan = match plan(path, cfg, disk) {
            Ok(p) => p,
            Err(blocked) => return blocked,
        };
        match write_atomic_if(path, &plan.cfg, &Expect::Bytes(plan.expect.as_deref())) {
            Ok(true) => {
                let disk = plan.cfg.to_json().unwrap_or_default().into_bytes();
                *cfg = plan.cfg;
                return Saved::Done { disk, outcome: plan.outcome };
            }
            Ok(false) => continue,
            Err(e) => return Saved::Failed(e.to_string()),
        }
    }
    Saved::Failed("config.json kept changing while it was being saved".into())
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
    use tessera_core::{write_atomic, Grid, Placement, Slot, PINNED_GRID};

    fn dir(name: &str) -> PathBuf {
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

    fn disk_cfg(p: &Path) -> Config {
        let Loaded::Parsed { cfg, .. } = load_file(p) else { panic!() };
        cfg
    }

    fn with_opacity(o: u8) -> Config {
        let mut c = Config::default();
        c.theme.opacity = o;
        c
    }

    #[test]
    fn blocked_or_unchanged_file() {
        let d = dir("plain");
        let p = d.join("config.json");
        let mut cfg = Config::default();
        assert_eq!(save_to(&p, &mut cfg, SaveState::Blocked(Unblock::TryAgain), None), Saved::Off);
        assert!(!p.exists());
        let Saved::Done { disk, outcome } = save_to(&p, &mut cfg, SaveState::Allowed, None) else { panic!() };
        assert_eq!(outcome, Outcome::default());
        assert_eq!(std::fs::read(&p).unwrap(), disk);
        // Our own last write is the remembered state, so the next save goes straight through.
        assert!(matches!(save_to(&p, &mut cfg, SaveState::Allowed, Some(&disk)), Saved::Done { .. }));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn start_from_defaults_writes() {
        let d = dir("defaults");
        let p = d.join("config.json");
        std::fs::write(&p, "{ bad").unwrap();
        let o = open(&p);
        assert_eq!(o.save, SaveState::Blocked(Unblock::StartFromDefaults));
        // What the "Start from defaults" button leaves: allowed, defaults, same remembered bytes.
        let mut cfg = Config::default();
        let r = save_to(&p, &mut cfg, SaveState::Allowed, o.disk.as_deref());
        assert!(matches!(r, Saved::Done { .. }), "{r:?}");
        assert!(matches!(load_file(&p), Loaded::Parsed { clean: true, .. }));
        assert_eq!(std::fs::read(d.join("config.json.bad")).unwrap(), b"{ bad");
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
        let Saved::Done { outcome, .. } = r else { panic!("{r:?}") };
        assert_eq!(outcome.taken, ["pins"]);
        assert!(outcome.conflict.is_none() && !d.join("config.json.bad").exists());
        assert_eq!(outcome.messages().1.as_deref(), Some("Changes made outside settings were kept: pins"));
        let on_disk = disk_cfg(&p);
        assert_eq!(on_disk.grids[0].slots.len(), 2);
        assert_eq!(on_disk.theme.corner_radius, 12);
        assert_eq!(cfg, on_disk);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn hand_edit_without_changes_here_is_kept_without_backup() {
        let d = dir("hand");
        let p = d.join("config.json");
        write_atomic(&p, &Config::default()).unwrap();
        let o = open(&p);
        let mut cfg = o.cfg;
        write_atomic(&p, &with_opacity(33)).unwrap();
        let Saved::Done { outcome, .. } = save_to(&p, &mut cfg, o.save, o.disk.as_deref()) else { panic!() };
        assert_eq!(outcome.taken, ["theme"]);
        assert_eq!(cfg.theme.opacity, 33);
        assert_eq!(disk_cfg(&p).theme.opacity, 33);
        assert!(!d.join("config.json.bad").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn both_sides_changed_keeps_mine_and_backs_up_theirs() {
        let d = dir("conflict");
        let p = d.join("config.json");
        write_atomic(&p, &Config::default()).unwrap();
        let o = open(&p);
        let mut cfg = o.cfg;
        cfg.theme.opacity = 60;
        write_atomic(&p, &with_opacity(33)).unwrap();
        let theirs_bytes = std::fs::read(&p).unwrap();
        let Saved::Done { outcome, .. } = save_to(&p, &mut cfg, o.save, o.disk.as_deref()) else { panic!() };
        assert_eq!(disk_cfg(&p).theme.opacity, 60);
        let b = outcome.conflict.clone().expect("conflict");
        assert_eq!(std::fs::read(&b).unwrap(), theirs_bytes);
        let (warning, note) = outcome.messages();
        assert!(warning.unwrap().contains("also changed outside settings"));
        assert!(note.is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn unknown_start_icon_survives_unrelated_save() {
        let d = dir("unknown-icon-save");
        let p = d.join("config.json");
        std::fs::write(&p, r#"{"taskbar":{"start_icon":"star"}}"#).unwrap();
        let o = open(&p);
        assert!(!o.dirty && o.warning.is_none());
        let mut cfg = o.cfg;
        cfg.theme.opacity = 75;
        let Saved::Done { outcome, .. } = save_to(&p, &mut cfg, o.save, o.disk.as_deref()) else { panic!() };
        assert_eq!(outcome, Outcome::default());
        assert!(!d.join("config.json.bad").exists());
        let on_disk = disk_cfg(&p);
        assert_eq!(on_disk.theme.opacity, 75);
        assert_eq!(on_disk.taskbar.start_icon, tessera_core::StartIcon::Other("star".into()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn unclean_external_edit_is_backed_up_and_reported() {
        let d = dir("unclean");
        let p = d.join("config.json");
        std::fs::write(&p, "{}").unwrap();
        let o = open(&p);
        let mut cfg = o.cfg;
        std::fs::write(&p, r#"{"taskbar":{"icon_sizee":40}}"#).unwrap();
        let Saved::Done { outcome, .. } = save_to(&p, &mut cfg, o.save, o.disk.as_deref()) else { panic!() };
        assert!(d.join("config.json.bad").exists());
        let w = outcome.messages().0.unwrap();
        assert!(w.starts_with("Some values in config.json could not be read") && w.contains("config.json.bad"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
