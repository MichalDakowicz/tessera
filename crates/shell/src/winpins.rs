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

use std::path::{Path, PathBuf};

use tessera_core::Slot;
use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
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

#[derive(Debug, PartialEq)]
enum Found {
    Lnk(String),
    Aumid(String),
}

/// Printable-ASCII runs of at least `min` characters, with their byte offset.
/// UTF-16 text is found by looking at both byte alignments.
fn runs(b: &[u8], min: usize) -> Vec<(usize, String, bool)> {
    let mut out = vec![];
    // Single-byte text.
    let mut start = None;
    for i in 0..=b.len() {
        let ok = i < b.len() && (0x20..0x7F).contains(&b[i]);
        match (ok, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                if i - s >= min {
                    out.push((s, String::from_utf8_lossy(&b[s..i]).into_owned(), false));
                }
                start = None;
            }
            _ => {}
        }
    }
    // UTF-16LE text, at either alignment.
    for parity in 0..2 {
        let mut s: Option<usize> = None;
        let mut text = String::new();
        let mut i = parity;
        while i < b.len() {
            let ok = i + 1 < b.len() && b[i + 1] == 0 && (0x20..0x7F).contains(&b[i]);
            if ok {
                if s.is_none() {
                    s = Some(i);
                    text.clear();
                }
                text.push(b[i] as char);
            } else if let Some(st) = s.take() {
                if text.len() >= min {
                    out.push((st, text.clone(), true));
                }
            }
            i += 2;
        }
    }
    out
}

fn is_aumid(s: &str) -> bool {
    s.contains('!')
        && s.contains('_')
        && !s.contains(' ')
        && !s.contains('\\')
        && !s.contains('/')
        && s.len() <= 130
        && !s.to_lowercase().ends_with(".png")
}

/// Pins found in a `Favorites` blob, in order of first appearance.
fn parse_favorites(b: &[u8], dir_has: &dyn Fn(&str) -> bool) -> Vec<Found> {
    let mut hits: Vec<(usize, Found)> = vec![];
    for (off, s, utf16) in runs(b, 6) {
        let lower = s.to_lowercase();
        if lower.ends_with(".lnk") && !s.contains('\\') && dir_has(&s) {
            hits.push((off, Found::Lnk(s)));
        } else if utf16 && is_aumid(&s) {
            hits.push((off, Found::Aumid(s)));
        }
    }
    hits.sort_by_key(|h| h.0);
    let mut seen = std::collections::HashSet::new();
    hits.into_iter()
        .filter_map(|(_, f)| {
            let key = match &f {
                Found::Lnk(s) | Found::Aumid(s) => s.to_lowercase(),
            };
            seen.insert(key).then_some(f)
        })
        .collect()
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

/// Change notifications for the pinned shortcuts folder and the Taskband key.
pub struct Watch {
    dir: HANDLE,
    reg_event: HANDLE,
    key: HKEY,
}

struct DirGuard(HANDLE);
impl Drop for DirGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = FindCloseChangeNotification(self.0);
        }
    }
}
struct EventGuard(HANDLE);
impl Drop for EventGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl Watch {
    /// # Safety
    ///
    /// Creates `dir`, `reg_event`, and `key` handles owned by `Watch` and closed in `Drop`; `d` is
    /// NUL-terminated for `FindFirstChangeNotificationW`.
    pub unsafe fn new() -> Option<Watch> {
        let d: Vec<u16> = pinned_dir().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
        let dir = FindFirstChangeNotificationW(
            PCWSTR(d.as_ptr()),
            false,
            FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME,
        )
        .ok()?;
        let dir = DirGuard(dir);
        let reg_event = EventGuard(CreateEventW(None, false, false, None).ok()?);
        let mut key = HKEY::default();
        RegOpenKeyExW(HKEY_CURRENT_USER, TASKBAND, None, KEY_NOTIFY, &mut key).ok().ok()?;
        let w = Watch { dir: dir.0, reg_event: reg_event.0, key };
        std::mem::forget(dir);
        std::mem::forget(reg_event);
        if !w.rearm_reg() {
            return None;
        }
        Some(w)
    }

    /// # Safety
    ///
    /// `self.key` and `self.reg_event` are live handles owned by `Watch` until `Drop`.
    unsafe fn rearm_reg(&self) -> bool {
        RegNotifyChangeKeyValue(self.key, false, REG_NOTIFY_CHANGE_LAST_SET, Some(self.reg_event), true).is_ok()
    }

    pub fn handles(&self) -> [HANDLE; 2] {
        [self.dir, self.reg_event]
    }

    /// Call after one of the handles fired.
    ///
    /// # Safety
    ///
    /// `self.dir`, `self.reg_event`, and `self.key` are live handles owned by `Watch`; `which` is
    /// one of `self.handles()`.
    pub unsafe fn rearm(&self, which: HANDLE) -> bool {
        if which == self.dir {
            FindNextChangeNotification(self.dir).is_ok()
        } else {
            self.rearm_reg()
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: `dir`, `reg_event`, and `key` are live handles owned by `Watch` and closed once.
        unsafe {
            let _ = FindCloseChangeNotification(self.dir);
            let _ = CloseHandle(self.reg_event);
            let _ = RegCloseKey(self.key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect()
    }

    #[test]
    fn keeps_order_and_dedupes() {
        let mut b = vec![0u8, 0x6E, 1, 0];
        b.extend(b"Discord.lnk");
        b.extend([0, 0, 0xFF]);
        b.extend(utf16("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"));
        b.extend([0, 0]);
        b.extend(utf16("Visual Studio Code.lnk"));
        b.extend([0, 0]);
        b.extend(utf16("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"));
        b.extend(utf16("Assets\\Square44x44Logo.png"));
        let got = parse_favorites(&b, &|n: &str| n != "Missing.lnk");
        assert_eq!(
            got,
            vec![
                Found::Lnk("Discord.lnk".into()),
                Found::Aumid("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify".into()),
                Found::Lnk("Visual Studio Code.lnk".into()),
            ]
        );
    }

    #[test]
    fn ignores_shortcuts_that_are_not_pinned() {
        let mut b = vec![];
        b.extend(b"COMET(~1.LNK");
        let got = parse_favorites(&b, &|_n: &str| false);
        assert!(got.is_empty());
    }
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
