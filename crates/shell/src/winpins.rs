//! Read the pins of the Windows taskbar, in their order. Read only: tessera
//! never writes to the Windows taskbar or its registry key.
//!
//! Windows keeps pins in two places. Desktop apps are shortcuts in
//! `%APPDATA%\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar`.
//! Packaged (Store) apps exist only in the `Favorites` blob of
//! `HKCU\...\Explorer\Taskband`. That blob is a list of shell items; it also
//! holds the order. Rather than parse every item type, this scans it for the
//! two things that identify a pin (a shortcut name or an AppUserModelID) and
//! keeps them in order of first appearance.

mod blob;
mod watch;

use blob::{parse_favorites, Found};
pub(crate) use watch::{Wake, Watches};

use std::path::{Path, PathBuf};

use tessera_core::Slot;
use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification, FILE_NOTIFY_CHANGE,
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
};
use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::CreateEventW;
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

pub const APPS_FOLDER: &str = r"shell:AppsFolder\";
const TASKBAND: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband");

fn pinned_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
        .join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar")
}

/// # Safety
///
/// Queries HKCU with static `w!` names, sizes `buf` from the reported byte length, and closes `key`.
unsafe fn read_favorites() -> Option<Vec<u8>> {
    let mut key = HKEY::default();
    if RegOpenKeyExW(HKEY_CURRENT_USER, TASKBAND, None, KEY_READ, &mut key).is_err() {
        return None;
    }
    let mut len = 0u32;
    let mut out = None;
    if RegQueryValueExW(key, w!("Favorites"), None, None, None, Some(&mut len)).is_ok() && len > 0 {
        let mut buf = vec![0u8; len as usize];
        if RegQueryValueExW(key, w!("Favorites"), None, None, Some(buf.as_mut_ptr()), Some(&mut len)).is_ok() {
            buf.truncate(len as usize);
            out = Some(buf);
        }
    }
    let _ = RegCloseKey(key);
    out
}

struct Registry {
    key: HKEY,
    event: HANDLE,
}

impl Registry {
    fn open() -> Option<Self> {
        // SAFETY: TASKBAND is NUL-terminated and key is valid out storage. Both
        // handles go into Self on success; close the event if opening the key fails.
        unsafe {
            let event = CreateEventW(None, false, false, None).ok()?;
            let mut key = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, TASKBAND, None, KEY_NOTIFY, &mut key).is_err() {
                let _ = CloseHandle(event);
                return None;
            }
            let watch = Self { key, event };
            watch.rearm().then_some(watch)
        }
    }

    fn handle(&self) -> HANDLE {
        self.event
    }

    fn rearm(&self) -> bool {
        // SAFETY: Self owns the local key and event on the registering UI thread.
        unsafe { RegNotifyChangeKeyValue(self.key, false, REG_NOTIFY_CHANGE_LAST_SET, Some(self.event), true).is_ok() }
    }
}

impl Drop for Registry {
    fn drop(&mut self) {
        // SAFETY: Self owns both handles. Close the key first to retire its event registration.
        unsafe {
            let _ = RegCloseKey(self.key);
            let _ = CloseHandle(self.event);
        }
    }
}

/// Target exe of a `.lnk`, so windows can be grouped under its pin.
///
/// # Safety
///
/// COM must be initialized on the calling thread; `w` is NUL-terminated for `Load` and `buf` is a
/// 520-`u16` stack buffer for `GetPath`.
pub unsafe fn lnk_exe(path: &Path) -> Option<String> {
    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    let file: IPersistFile = link.cast().ok()?;
    let w: Vec<u16> = path.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    file.Load(PCWSTR(w.as_ptr()), STGM_READ).ok()?;
    let mut buf = [0u16; 520];
    link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let target = String::from_utf16_lossy(&buf[..n]);
    (!target.is_empty()).then(|| Path::new(&target).file_name().map(|f| f.to_string_lossy().to_lowercase())).flatten()
}

/// The Windows taskbar pins as slots, in the Windows order.
///
/// # Safety
///
/// Reads HKCU `Taskband\Favorites` via `read_favorites` and inspects local `.lnk` files.
pub unsafe fn read() -> Vec<Slot> {
    let dir = pinned_dir();
    let Some(blob) = read_favorites() else { return vec![] };
    let has = |name: &str| dir.join(name).is_file();
    let mut seen = std::collections::HashSet::new();
    parse_favorites(&blob, &has)
        .into_iter()
        .map(|f| match f {
            // The blob stores 8.3 short names (COMET(~1.LNK) next to long ones; the
            // canonical path is the same file either way, so they collapse into one pin.
            Found::Lnk(name) => {
                let full = dir.join(&name);
                let canon = std::fs::canonicalize(&full).unwrap_or(full);
                let text = canon.to_string_lossy();
                let text = text.strip_prefix(r"\\?\").unwrap_or(&text).to_string();
                Slot::App { path: text, label: None }
            }
            Found::Aumid(id) => Slot::App {
                path: format!("{APPS_FOLDER}{id}"),
                label: id.rsplit('!').next().map(str::to_string).filter(|l| !l.is_empty()),
            },
        })
        .filter(|s| match s {
            Slot::App { path, .. } => seen.insert(path.to_lowercase()),
            _ => true,
        })
        .collect()
}

#[cfg(test)]
mod live {
    use super::*;

    /// Prints what this machine's Windows taskbar yields. Run with
    /// `cargo test -p tessera -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn print_pins() {
        // SAFETY: initializes COM on this test thread before calling `read` and `lnk_exe`.
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
            for s in read() {
                if let Slot::App { path, .. } = &s {
                    let exe = if path.to_lowercase().ends_with(".lnk") { lnk_exe(Path::new(path)) } else { None };
                    println!("{path}  exe={exe:?}");
                }
            }
        }
    }
}
