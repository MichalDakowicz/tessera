//! Pins: building them from config slots, freeing them, and editing the local pinned grid.

use super::*;

pub(crate) unsafe fn pin_from(s: &Slot, with_img: bool) -> Option<Pin> {
    // Only bar pins draw the shell image; group items and Start tiles draw the HICON.
    let px = if with_img { STATE.with(|s| icon_px(&s.borrow())) } else { 0 };
    let image = |f: &dyn Fn() -> Option<logo::Img>| if with_img { f() } else { None };
    let blank = |label: String, target: Option<String>| Pin {
        label,
        target,
        exe: String::new(),
        icon: HICON::default(),
        img: None,
        aumid: None,
        local: None,
        synced: false,
        items: vec![],
    };
    match s {
        Slot::Empty => None,
        // A packaged app pinned in Windows: no exe path, only its AppUserModelID.
        Slot::App { path, label } if path.starts_with(winpins::APPS_FOLDER) => {
            let aumid = &path[winpins::APPS_FOLDER.len()..];
            let name = label
                .clone()
                .filter(|l| !l.is_empty())
                .unwrap_or_else(|| aumid.rsplit('!').next().unwrap_or(aumid).to_string());
            Some(Pin {
                aumid: Some(aumid.to_string()),
                img: image(&|| shellimg::from_aumid(aumid, px)),
                ..blank(name, Some(path.clone()))
            })
        }
        Slot::App { path, label } | Slot::Folder { path, label } => {
            let resolved = resolve(path);
            let is_app = matches!(s, Slot::App { .. });
            let is_lnk = resolved.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
            let exe = match (is_app, is_lnk) {
                (false, _) => String::new(),
                (true, true) => winpins::lnk_exe(&resolved).unwrap_or_default(),
                (true, false) => file_name_lower(&resolved),
            };
            let name = label.clone().filter(|l| !l.is_empty()).unwrap_or_else(|| {
                resolved.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone())
            });
            Some(Pin {
                exe,
                icon: file_icon(&resolved),
                img: image(&|| shellimg::from_path(&resolved, px)),
                ..blank(name, Some(path.clone()))
            })
        }
        Slot::Group { label, items } => {
            let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
            Some(Pin {
                icon: file_icon(&home),
                img: image(&|| shellimg::from_path(&home, px)),
                items: items.iter().filter_map(|i| pin_from(i, false)).collect(),
                ..blank(label.clone(), None)
            })
        }
    }
}

/// Windows pins first (when synced), then tessera's own, skipping duplicates.
pub(crate) unsafe fn build_pins(cfg: &Config) -> Vec<Pin> {
    let mut out: Vec<Pin> = vec![];
    if cfg.taskbar.sync_windows_pins {
        for s in winpins::read() {
            if let Some(mut p) = pin_from(&s, true) {
                p.synced = true;
                out.push(p);
            }
        }
    }
    let same = |a: &Pin, b: &Pin| match (&a.target, &b.target) {
        (Some(x), Some(y)) => x.eq_ignore_ascii_case(y) || (!a.exe.is_empty() && a.exe == b.exe),
        _ => false,
    };
    for g in cfg.grids.iter().filter(|g| g.placement == Placement::InTaskbar) {
        for (i, s) in g.slots.iter().enumerate() {
            if let Some(mut p) = pin_from(s, true) {
                if g.name == PINNED_GRID {
                    p.local = Some(i);
                }
                if p.local.is_none() || !out.iter().any(|o| same(o, &p)) {
                    out.push(p);
                }
            }
        }
    }
    out
}

pub(crate) unsafe fn free_pins(pins: &mut Vec<Pin>) {
    for mut p in pins.drain(..) {
        if !p.icon.is_invalid() {
            let _ = DestroyIcon(p.icon);
        }
        free_pins(&mut p.items);
    }
}

// ---------------------------------------------------------------- pin editing

pub(crate) const PINNED_GRID: &str = "Pinned";

/// The grid that holds pins made from the bar. Created on first use.
pub(crate) fn pinned_grid(cfg: &mut Config) -> &mut Grid {
    let at = cfg.grids.iter().position(|g| g.name == PINNED_GRID && g.placement == Placement::InTaskbar);
    let at = at.unwrap_or_else(|| {
        cfg.grids.push(Grid {
            name: PINNED_GRID.into(),
            placement: Placement::InTaskbar,
            columns: 1,
            rows: 1,
            slots: vec![],
        });
        cfg.grids.len() - 1
    });
    &mut cfg.grids[at]
}

/// Write `config.json` atomically; the config watcher then reloads the bar.
/// Skipped when the file on disk could not be backed up first.
pub(crate) fn save_config(cfg: &Config) {
    let dir = config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("config.json");
    if !keep_unreadable(&path) {
        return;
    }
    if let Ok(json) = cfg.to_json() {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// Before `path` is overwritten: if its bytes do not decode or do not parse strictly, copy
/// them to `config.json.bad`. Returns false when the file exists but could not be read or
/// backed up, so the caller must not overwrite it (losing a pin edit beats losing the file).
fn keep_unreadable(path: &Path) -> bool {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => return e.kind() == std::io::ErrorKind::NotFound,
    };
    let strict_ok = tessera_core::decode_config_bytes(&bytes).is_some_and(|t| Config::from_json(&t).is_ok())
        && !tessera_core::is_utf16_config(&bytes);
    strict_ok || std::fs::write(path.with_extension("json.bad"), &bytes).is_ok()
}

/// Apply `edit` to a copy of the current config and save it.
pub(crate) fn edit_pins(edit: impl FnOnce(&mut Grid)) {
    let mut cfg = STATE.with(|s| s.borrow().cfg.clone());
    let g = pinned_grid(&mut cfg);
    edit(g);
    g.columns = g.slots.len().clamp(1, 255) as u8;
    g.rows = 1;
    save_config(&cfg);
}

/// Move local pin `from` to where local pin `to` is. False if either is not local.
pub(crate) fn reorder_pin(from: usize, to: usize) -> bool {
    let (a, b) = STATE.with(|s| {
        let s = s.borrow();
        (s.pins.get(from).and_then(|p| p.local), s.pins.get(to).and_then(|p| p.local))
    });
    let (Some(a), Some(b)) = (a, b) else { return false };
    edit_pins(|g| {
        if a < g.slots.len() && b < g.slots.len() {
            let slot = g.slots.remove(a);
            g.slots.insert(b, slot);
        }
    });
    true
}

pub(crate) fn pin_local(from: &Win) {
    let path = match &from.aumid {
        Some(a) => format!("{}{a}", winpins::APPS_FOLDER),
        None => from.path.clone(),
    };
    if path.is_empty() {
        return;
    }
    edit_pins(|g| g.slots.push(Slot::App { path, label: None }));
}

/// Slots of every Start menu grid, with groups expanded into their items.
pub(crate) unsafe fn build_start_tiles(cfg: &Config) -> Vec<Pin> {
    let mut out = vec![];
    for p in cfg
        .grids
        .iter()
        .filter(|g| g.placement == Placement::StartMenu)
        .flat_map(|g| g.slots.iter())
        .filter_map(|s| pin_from(s, false))
    {
        if p.target.is_none() {
            let mut p = p;
            if !p.icon.is_invalid() {
                let _ = DestroyIcon(p.icon);
            }
            out.append(&mut p.items);
        } else {
            out.push(p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreadable_config_is_kept_as_bad() {
        let dir = std::env::temp_dir().join(format!("tessera-bad-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("config.json");
        let bad = dir.join("config.json.bad");
        assert!(keep_unreadable(&path), "missing file is fine");
        std::fs::write(&path, "{ not json").unwrap();
        assert!(keep_unreadable(&path));
        assert_eq!(std::fs::read_to_string(&bad).unwrap(), "{ not json");
        // Non-UTF-8 bytes are backed up byte for byte.
        std::fs::write(&path, b"{\"p\":\"caf\xE9\"}").unwrap();
        assert!(keep_unreadable(&path));
        assert_eq!(std::fs::read(&bad).unwrap(), b"{\"p\":\"caf\xE9\"}");
        // A good file (with BOM) is left alone.
        std::fs::remove_file(&bad).unwrap();
        std::fs::write(&path, "\u{feff}{}").unwrap();
        assert!(keep_unreadable(&path));
        assert!(!bad.exists());
        // If the backup cannot be written, the save must be skipped.
        std::fs::write(&path, "{ not json").unwrap();
        std::fs::create_dir(&bad).unwrap();
        assert!(!keep_unreadable(&path));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
