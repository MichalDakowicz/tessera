//! Recently opened files for the Start menu's "Recommended" list, read from the user's Windows
//! Recent folder (`%APPDATA%\Microsoft\Windows\Recent`) on the Start scan thread: the newest
//! shortcuts first, resolved to their targets, files only, one row per target. Honours the
//! Windows setting "Show recently opened items in Start" (`Start_TrackDocs`).

use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::MAX_PATH;
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, FILE_ATTRIBUTE_DIRECTORY};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    COINIT_DISABLE_OLE1DDE, STGM_READ,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::System::WindowsProgramming::DRIVE_FIXED;
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

use super::start_ago::Clock;
use super::wide;

/// Rows in the Recommended list: three rows of two, as Windows shows.
pub(super) const MAX: usize = 6;
/// Shortcuts resolved at most to find `MAX` files: stale and duplicate ones are skipped.
const CANDIDATES: usize = 32;

/// A recent file: its name, its path (opened, and the icon's source) and when it was opened.
pub(super) struct Recent {
    pub(super) name: String,
    pub(super) path: String,
    pub(super) when: String,
}

/// The newest recent files, at most `MAX`; empty when Windows is set not to show them.
pub(super) fn read(cancel: &AtomicBool) -> Vec<Recent> {
    if !tracking() {
        return vec![];
    }
    let Some(dir) = std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join(r"Microsoft\Windows\Recent")) else {
        return vec![];
    };
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    // Find data carries each shortcut's modified time, when its target was last opened.
    let links = rd.flatten().filter_map(|e| {
        let p = e.path();
        let lnk = p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk"));
        let m = e.metadata().ok().filter(|m| lnk && m.is_file())?;
        Some((m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64, p))
    });
    let links = newest(links.collect(), CANDIDATES);
    // SAFETY: the scan thread; the apartment is left before returning and the link object is
    // released inside `targets`.
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_err() {
            return vec![];
        }
        let clock = Clock::now();
        // The link object is released inside `dedupe`, before the apartment is left.
        let out =
            dedupe(targets(&links, cancel), MAX).into_iter().map(|(t, path)| recent(path, clock.text(t))).collect();
        CoUninitialize();
        out
    }
}

/// Whether Windows shows recently opened items in Start: on unless `Start_TrackDocs` is 0.
fn tracking() -> bool {
    let (mut v, mut n) = (1u32, 4u32);
    // SAFETY: static terminated strings; `v` and `n` are live locals of the size passed.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"),
            w!("Start_TrackDocs"),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::from_mut(&mut v).cast()),
            Some(&mut n),
        )
    };
    rc.is_err() || v != 0
}

/// The `n` newest of `(time, path)`, newest first.
fn newest(mut links: Vec<(i64, PathBuf)>, n: usize) -> Vec<(i64, PathBuf)> {
    links.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
    links.truncate(n);
    links
}

/// One row per target (case-insensitive), first (newest) kept, at most `max`.
fn dedupe(found: impl Iterator<Item = (i64, String)>, max: usize) -> Vec<(i64, String)> {
    let mut seen: Vec<String> = Vec::with_capacity(max);
    let mut out = Vec::with_capacity(max);
    for (t, path) in found {
        if out.len() == max {
            break;
        }
        let key = path.to_lowercase();
        if !seen.contains(&key) {
            seen.push(key);
            out.push((t, path));
        }
    }
    out
}

fn recent(path: String, when: String) -> Recent {
    let name = Path::new(&path).file_name().map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
    Recent { name, path, when }
}

/// The file targets of `links`, in order, skipping folders, shortcuts without a file target and
/// local files that are gone. Lazy, so resolving stops once enough are found.
///
/// # Safety
///
/// COM must be initialized on this thread for as long as the iterator is used.
unsafe fn targets<'a>(links: &'a [(i64, PathBuf)], cancel: &'a AtomicBool) -> impl Iterator<Item = (i64, String)> + 'a {
    let link: Option<IShellLinkW> = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok();
    links.iter().take_while(move |_| !cancel.load(Ordering::Relaxed)).filter_map(move |(t, p)| {
        // SAFETY: COM is live per the contract; the path buffers outlive each call.
        let target = unsafe { target(link.as_ref()?, p)? };
        is_file(&target).then_some((*t, target))
    })
}

/// The path a shortcut points at, when it points at the file system.
unsafe fn target(link: &IShellLinkW, lnk: &Path) -> Option<String> {
    let file: IPersistFile = link.cast().ok()?;
    let path = wide(&lnk.to_string_lossy());
    file.Load(PCWSTR(path.as_ptr()), STGM_READ).ok()?;
    let mut buf = [0u16; MAX_PATH as usize];
    // No resolve: that may search the disk or the network for a moved target.
    link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    (n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
}

/// Whether `path` is a file to list. Only a path on a local fixed drive is checked on disk, so
/// a share that is offline cannot stall the scan; others count as files when they have an
/// extension, as folders rarely do.
fn is_file(path: &str) -> bool {
    let p = Path::new(path);
    match local_root(path) {
        // SAFETY: `root` is a terminated "X:\" string that outlives the call; nothing is opened.
        Some(root) if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } == DRIVE_FIXED => {
            p.metadata().is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_DIRECTORY.0 == 0)
        }
        _ => p.extension().is_some(),
    }
}

/// The terminated drive root ("C:\") of a plain drive-letter path.
fn local_root(path: &str) -> Option<[u16; 4]> {
    let b = path.as_bytes();
    let d = *b.first().filter(|c| c.is_ascii_alphabetic())?;
    (b.get(1) == Some(&b':') && matches!(b.get(2), Some(b'\\' | b'/'))).then_some([d.into(), 58, 92, 0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_shortcuts_come_first() {
        let links = vec![(5, "a".into()), (9, "b".into()), (1, "c".into()), (7, "d".into())];
        let got: Vec<i64> = newest(links, 3).into_iter().map(|(t, _)| t).collect();
        assert_eq!(got, vec![9, 7, 5]);
        assert!(newest(vec![], 3).is_empty());
    }

    #[test]
    fn one_row_per_target_newest_kept() {
        let found = [(9, r"C:\a.txt"), (8, r"C:\A.TXT"), (7, r"C:\b.txt"), (6, r"C:\c.txt"), (5, r"C:\d.txt")];
        let got = dedupe(found.iter().map(|&(t, p)| (t, p.to_string())), 3);
        assert_eq!(got, vec![(9, r"C:\a.txt".into()), (7, r"C:\b.txt".into()), (6, r"C:\c.txt".into())]);
    }

    #[test]
    fn rows_are_named_after_the_file() {
        let r = recent(r"C:\Users\me\Report.pdf".into(), "2h ago".into());
        assert_eq!((r.name.as_str(), r.when.as_str()), ("Report.pdf", "2h ago"));
    }

    #[test]
    fn only_drive_letter_paths_are_checked_on_disk() {
        assert_eq!(local_root(r"C:\x.txt"), Some([67, 58, 92, 0]));
        assert_eq!(local_root(r"\\server\share\x.txt"), None);
        assert_eq!(local_root("C:x"), None);
        assert!(is_file(r"\\server\share\report.docx"));
        assert!(!is_file(r"\\server\share\folder"));
        assert!(!is_file(env!("CARGO_MANIFEST_DIR")));
        assert!(is_file(concat!(env!("CARGO_MANIFEST_DIR"), r"\Cargo.toml")));
    }
}
