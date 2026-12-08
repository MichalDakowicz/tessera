//! Pins: building them from config slots, freeing them, and editing the local pinned grid.

use super::*;
use tessera_core::FolderOpen;

pub(crate) fn grids_at(cfg: &Config, placement: Placement) -> impl Iterator<Item = &Grid> {
    cfg.grids.iter().filter(move |g| g.placement == placement)
}

/// # Safety
///
/// Must run on the COM/GDI+-initialized UI thread; the returned `Pin` owns its `HICON` and must be
/// freed via `free_pins`.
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
        contents: false,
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
            let img = image(&|| shellimg::from_aumid(aumid, px));
            // An uninstalled app has no shell image; tiles and group items only draw the HICON.
            let icon = if img.is_none() { stock_icon(SIID_APPLICATION) } else { HICON::default() };
            Some(Pin { aumid: Some(aumid.to_string()), img, icon, ..blank(name, Some(path.clone())) })
        }
        Slot::App { path, label } | Slot::Folder { path, label, .. } => {
            let resolved = resolve(path);
            let is_app = matches!(s, Slot::App { .. });
            let is_lnk = resolved.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
            let exe = match (is_app, is_lnk) {
                (false, _) => String::new(),
                (true, true) if cfg::path_probe::is_fixed(&resolved) => winpins::lnk_exe(&resolved).unwrap_or_default(),
                (true, true) => String::new(),
                (true, false) => file_name_lower(&resolved),
            };
            let name = label.clone().filter(|l| !l.is_empty()).unwrap_or_else(|| {
                resolved.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone())
            });
            let img = image(&|| shellimg::from_path(&resolved, px));
            // Bar and overflow both prefer the shell image when it exists.
            let icon = if img.is_none() { pin_icon(&resolved, is_app) } else { HICON::default() };
            let contents = matches!(s, Slot::Folder { open: FolderOpen::Contents, .. });
            Some(Pin { exe, icon, img, contents, ..blank(name, Some(path.clone())) })
        }
        Slot::Group { label, items } => {
            let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
            let img = image(&|| shellimg::from_path(&home, px));
            Some(Pin {
                icon: if img.is_none() { pin_icon(&home, false) } else { HICON::default() },
                img,
                items: items.iter().filter_map(|i| pin_from(i, false)).collect(),
                ..blank(label.clone(), None)
            })
        }
    }
}

/// Windows pins first (when synced), then tessera's own, skipping duplicates.
///
/// # Safety
///
/// Must run on the COM/GDI+-initialized UI thread; the caller owns the returned pins and must free
/// them with `free_pins`.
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
    for g in grids_at(cfg, Placement::InTaskbar) {
        for (i, s) in g.slots.iter().enumerate() {
            if let Some(mut p) = pin_from(s, true) {
                if g.name == PINNED_GRID {
                    p.local = Some(i);
                }
                if p.local.is_none() || !out.iter().any(|o| same(o, &p)) {
                    out.push(p);
                } else {
                    free_pin(p);
                }
            }
        }
    }
    out
}

/// # Safety
///
/// Each `Pin` in `pins` must hold an owned or default `HICON` that has not already been destroyed.
pub(crate) unsafe fn free_pins(pins: Vec<Pin>) {
    for p in pins {
        free_pin(p);
    }
}

/// The pin owns its icon, including when a synced pin duplicates this local one.
///
/// # Safety
///
/// `pin.icon` must be an owned or default `HICON` that is destroyed once here.
unsafe fn free_pin(pin: Pin) {
    if !pin.icon.is_invalid() {
        let _ = DestroyIcon(pin.icon);
    }
    free_pins(pin.items);
}

// ---------------------------------------------------------------- pin editing

/// What identifies a slot when an index alone could be stale: the path of an app or folder,
/// the label of a group.
fn slot_key(s: &Slot) -> Option<&str> {
    match s {
        Slot::App { path, .. } | Slot::Folder { path, .. } => Some(path),
        Slot::Group { label, .. } => Some(label),
        Slot::Empty => None,
    }
}

/// The same key for a bar pin built from that slot.
pub(crate) fn pin_key(p: &Pin) -> String {
    p.target.clone().unwrap_or_else(|| p.label.clone())
}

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

// `MessageBeep` is in the windows crate's `Win32_System_Diagnostics_Debug` feature, which
// the shell does not otherwise need; user32 is already linked, so declare it directly.
#[link(name = "user32")]
// SAFETY: `user32.dll` exports `BOOL WINAPI MessageBeep(UINT uType)` with the system ABI.
unsafe extern "system" {
    fn MessageBeep(utype: u32) -> i32;
}
/// `MB_ICONWARNING`.
const MB_ICONWARNING_BEEP: u32 = 0x30;

/// Apply `edit` to the config as it is on disk (not the in-memory copy, which may be defaults
/// because the file was unreadable) and save it. `expect` lists (slot index, key) pairs the
/// disk grid must still have, since the indices came from memory and the file may have changed
/// since; if any differs the edit is skipped. Skipped too when the shared rule forbids a write
/// (unreadable file, or one needing cleaning that could not be backed up) or the write fails.
/// A skipped edit beeps.
pub(crate) fn edit_pins(expect: &[(usize, String)], edit: impl FnOnce(&mut Grid) + Clone) {
    if !try_edit_pins(expect, edit) {
        beep();
    }
}

/// The warning beep, for an action that could not be done.
pub(crate) fn beep() {
    // SAFETY: MessageBeep takes only a constant and touches no memory of ours.
    unsafe {
        MessageBeep(MB_ICONWARNING_BEEP);
    }
}

fn try_edit_pins(expect: &[(usize, String)], edit: impl FnOnce(&mut Grid) + Clone) -> bool {
    let path = config_path();
    // The file may change between reading it and replacing it; then edit once more.
    for _ in 0..2 {
        let Some((mut cfg, bytes)) = tessera_core::load_for_edit_bytes(&path) else { return false };
        let g = pinned_grid(&mut cfg);
        let matches = |(i, key): &(usize, String)| g.slots.get(*i).and_then(slot_key).is_some_and(|k| k == key);
        if !expect.iter().all(matches) {
            return false;
        }
        edit.clone()(g);
        g.columns = g.slots.len().clamp(1, 255) as u8;
        g.rows = 1;
        // The config watcher then reloads the bar.
        match tessera_core::write_atomic_if(&path, &cfg, &tessera_core::Expect::Bytes(bytes.as_deref())) {
            Ok(true) => return true,
            Ok(false) => continue,
            Err(_) => return false,
        }
    }
    false
}

/// Move local pin `from` to where local pin `to` is. False if either is not local.
pub(crate) fn reorder_pin(from: usize, to: usize) -> bool {
    let (a, b) = STATE.with(|s| {
        let s = s.borrow();
        let at = |i: usize| s.pins.get(i).and_then(|p| p.local.map(|l| (l, pin_key(p))));
        (at(from), at(to))
    });
    let (Some(a), Some(b)) = (a, b) else { return false };
    let (a, b, expect) = (a.0, b.0, [a, b]);
    edit_pins(&expect, |g| {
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
    edit_pins(&[], |g| g.slots.push(Slot::App { path, label: None }));
}

/// Slots of every Start menu grid, with groups expanded into their items.
///
/// # Safety
///
/// Must run on the COM-initialized UI thread; the caller owns the returned `Pin` icons and must
/// free them with `free_pins`.
pub(crate) unsafe fn build_start_tiles(cfg: &Config) -> Vec<Pin> {
    let mut out = vec![];
    for p in grids_at(cfg, Placement::StartMenu).flat_map(|g| g.slots.iter()).filter_map(|s| pin_from(s, false)) {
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
