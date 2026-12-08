//! The bar context menu and the lookups behind it.

use super::*;
use std::os::windows::ffi::OsStrExt;

pub(crate) const CMD_CLOSE: usize = 1;
pub(crate) const CMD_SETTINGS: usize = 2;
pub(crate) const CMD_EXIT: usize = 3;
pub(crate) const CMD_PIN: usize = 4;
pub(crate) const CMD_UNPIN: usize = 5;
pub(crate) const CMD_LEFT: usize = 6;
pub(crate) const CMD_RIGHT: usize = 7;

/// # Safety
///
/// `hwnd` must be the live bar window on the UI thread with no `STATE` borrow held across
/// `dark_menu::sync`, `track`, `open_settings`, or `DestroyWindow`; `track` destroys the menu.
pub(crate) unsafe fn context_menu(hwnd: HWND, target: Option<Kind>) {
    dark_menu::sync(STATE.with(|s| s.borrow().pal.dark));
    let Ok(menu) = CreatePopupMenu() else { return };
    // What this button can do depends on what it is.
    let wins = button_windows(target);
    let (pin_local_idx, synced, pin_target) = STATE.with(|s| {
        let s = s.borrow();
        match target {
            Some(Kind::Win(g)) => {
                let first = groups(&s).get(g).and_then(|ws| ws.first().copied()).map(|j| &s.wins[j]);
                (
                    None,
                    false,
                    first.filter(|w| (w.aumid.is_some() || !w.path.is_empty()) && !pinned_exe(&s, w)).map(pin_snapshot),
                )
            }
            Some(Kind::Pin(i)) => {
                let max = s.pins.iter().filter_map(|p| p.local).max();
                (s.pins[i].local.map(|l| (l, max, pin_key(&s.pins[i]))), s.pins[i].synced, None)
            }
            _ => (None, false, None),
        }
    });
    if !wins.is_empty() {
        let label = if wins.len() > 1 { w!("Close all windows") } else { w!("Close window") };
        let _ = AppendMenuW(menu, MF_STRING, CMD_CLOSE, label);
    }
    if pin_target.is_some() {
        let _ = AppendMenuW(menu, MF_STRING, CMD_PIN, w!("Pin to taskbar"));
    }
    if let Some((local, max, _)) = &pin_local_idx {
        let (local, max) = (*local, *max);
        let _ = AppendMenuW(menu, MF_STRING, CMD_UNPIN, w!("Unpin from taskbar"));
        let left = if local > 0 { MF_STRING } else { MF_GRAYED };
        let right = if Some(local) < max { MF_STRING } else { MF_GRAYED };
        let _ = AppendMenuW(menu, left, CMD_LEFT, w!("Move left"));
        let _ = AppendMenuW(menu, right, CMD_RIGHT, w!("Move right"));
    }
    if synced {
        let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, w!("Pinned in the Windows taskbar"));
    }
    if !wins.is_empty() || pin_local_idx.is_some() || synced {
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    }
    let _ = AppendMenuW(menu, MF_STRING, CMD_SETTINGS, w!("tessera settings"));
    let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, w!("Exit tessera"));
    let cmd = track(hwnd, menu);
    match cmd {
        CMD_CLOSE => {
            for h in &wins {
                let _ = PostMessageW(Some(*h), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        CMD_PIN => {
            if let Some((aumid, path)) = pin_target {
                pin_local(&Win {
                    hwnd: HWND::default(),
                    title: String::new(),
                    exe: String::new(),
                    icon: HICON::default(),
                    img: None,
                    aumid,
                    path,
                    title_px: 0,
                });
            }
        }
        CMD_UNPIN | CMD_LEFT | CMD_RIGHT => {
            if let Some((local, _, key)) = pin_local_idx.clone() {
                edit_pins(&[(local, key)], |g| match cmd {
                    CMD_UNPIN if local < g.slots.len() => {
                        g.slots.remove(local);
                    }
                    CMD_LEFT if local > 0 && local < g.slots.len() => g.slots.swap(local, local - 1),
                    CMD_RIGHT if local + 1 < g.slots.len() => g.slots.swap(local, local + 1),
                    _ => {}
                });
            }
        }
        CMD_SETTINGS => open_settings(Some(hwnd)),
        CMD_EXIT => {
            let _ = DestroyWindow(hwnd);
        }
        _ => {}
    }
}

/// Show `menu` at the cursor as the bar's context menu, destroy it, and return the chosen
/// command (0 for none).
///
/// # Safety
///
/// `hwnd` must be the live bar window on the UI thread and `menu` a popup menu this call now
/// owns. No `STATE` borrow may be held: `SetForegroundWindow` and `TrackPopupMenuEx` pump.
pub(crate) unsafe fn track(hwnd: HWND, menu: HMENU) -> usize {
    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let bottom = STATE.with(|s| matches!(s.borrow().cfg.taskbar.position, Edge::Bottom));
    let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON | if bottom { TPM_BOTTOMALIGN } else { TRACK_POPUP_MENU_FLAGS(0) };
    let _ = SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenuEx(menu, flags.0, pt.x, pt.y, hwnd, None).0 as usize;
    let _ = DestroyMenu(menu);
    cmd
}

/// Open `path` with its default verb, parented to `owner` if given.
///
/// # Safety
///
/// `owner` must be `None` or a live window handle, and no `STATE` borrow may be held: the shell
/// pumps messages during the call.
pub(crate) unsafe fn shell_open(owner: Option<HWND>, path: &str) {
    let t = wide(path);
    // SAFETY: `t` is terminated and outlives the call.
    ShellExecuteW(owner, w!("open"), PCWSTR(t.as_ptr()), None, None, SW_SHOWNORMAL);
}

/// Launch tessera-config.exe from tessera.exe's folder. Call with no state borrow held.
///
/// # Safety
///
/// `owner` must be `None` or a live window handle, and no `STATE` borrow may be held across `ShellExecuteW`.
pub(crate) unsafe fn open_settings(owner: Option<HWND>) {
    if let Some(exe) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("tessera-config.exe"))) {
        // Kept as UTF-16 end to end, so a path that is not valid Unicode still resolves.
        let d: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: `d` is terminated and outlives the call.
        ShellExecuteW(owner, w!("open"), PCWSTR(d.as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

/// The windows behind a button: a group's, or a pin's running ones.
pub(crate) fn button_windows(kind: Option<Kind>) -> Vec<HWND> {
    STATE.with(|s| {
        let s = s.borrow();
        match kind {
            Some(Kind::Win(g)) => {
                groups(&s).get(g).map(|ws| ws.iter().map(|&j| s.wins[j].hwnd).collect()).unwrap_or_default()
            }
            Some(Kind::Pin(i)) => pin_wins(&s, i).iter().map(|&j| s.wins[j].hwnd).collect(),
            _ => vec![],
        }
    })
}

pub(crate) fn win_at(kind: Option<Kind>) -> Option<HWND> {
    match kind {
        Some(Kind::Win(_)) => button_windows(kind).first().copied(),
        _ => None,
    }
}

fn pin_snapshot(w: &Win) -> (Option<String>, String) {
    (w.aumid.clone(), w.path.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_target_is_a_snapshot() {
        let mut win = Win {
            hwnd: HWND::default(),
            title: String::new(),
            exe: String::new(),
            icon: HICON::default(),
            img: None,
            aumid: Some("app".into()),
            path: "first".into(),
            title_px: 0,
        };
        let snapshot = pin_snapshot(&win);
        win.path = "second".into();
        assert_eq!(snapshot, (Some("app".into()), "first".into()));
    }
}
