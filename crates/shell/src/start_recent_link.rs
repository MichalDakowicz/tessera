//! Recent shortcut targets for the Start menu's Recommended list (see `start_recent`): each
//! shortcut resolved without UI, search or network, and kept only when it points at an existing
//! file on a local fixed drive. Nothing here touches a share or a device path.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{HWND, MAX_PATH};
use windows::Win32::Storage::FileSystem::{
    GetDriveTypeW, GetFileAttributesW, FILE_ATTRIBUTE_DEVICE, FILE_ATTRIBUTE_DIRECTORY, INVALID_FILE_ATTRIBUTES,
};
use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
use windows::Win32::System::WindowsProgramming::DRIVE_FIXED;
use windows::Win32::UI::Shell::{
    IShellLinkW, ShellLink, SLR_NOLINKINFO, SLR_NOSEARCH, SLR_NOTRACK, SLR_NOUPDATE, SLR_NO_UI,
};

use super::wide;

/// `IShellLink::Resolve` flags: no UI, no search, no link tracking or link info, no rewrite of
/// the shortcut, and a 1 ms timeout in the high word (honoured with `SLR_NO_UI`).
const RESOLVE: u32 =
    (SLR_NO_UI.0 | SLR_NOSEARCH.0 | SLR_NOTRACK.0 | SLR_NOLINKINFO.0 | SLR_NOUPDATE.0) as u32 | (1 << 16);

/// The local file targets of `links`, in order. Lazy, so resolving stops once enough are found,
/// and it stops at once when `cancel` is set.
///
/// # Safety
///
/// COM must be initialized on this thread for as long as the iterator is used.
pub(super) unsafe fn targets<'a>(
    links: &'a [(i64, PathBuf)],
    cancel: &'a AtomicBool,
) -> impl Iterator<Item = (i64, String)> + 'a {
    let link: Option<IShellLinkW> = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok();
    links.iter().take_while(move |_| !cancel.load(Ordering::Relaxed)).filter_map(move |(t, p)| {
        // SAFETY: COM is live per the contract; the path buffers outlive each call.
        let target = unsafe { target(link.as_ref()?, p)? };
        Some((*t, target))
    })
}

/// The local file a shortcut points at. The stored path is checked before `Resolve`, so a link
/// to a share or a device is dropped before anything can reach for it, and the resolved path is
/// checked again.
unsafe fn target(link: &IShellLinkW, lnk: &Path) -> Option<String> {
    let file: IPersistFile = link.cast().ok()?;
    let path = wide(&lnk.to_string_lossy());
    file.Load(PCWSTR(path.as_ptr()), STGM_READ).ok()?;
    if !path_of(link).is_some_and(|p| local_root(&p).is_some()) {
        return None;
    }
    // A failed resolve (a target that is gone) leaves the stored path, which the check drops.
    let _ = link.Resolve(HWND::default(), RESOLVE);
    path_of(link).filter(|p| local_file(p))
}

/// The path the shortcut holds, environment strings expanded; no resolving.
unsafe fn path_of(link: &IShellLinkW) -> Option<String> {
    let mut buf = [0u16; MAX_PATH as usize];
    link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    (n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
}

/// Whether `path` is an existing file (not a folder or device) on a local fixed drive. A share,
/// a `\\?\` or `\\.\` path, or a removable, network or optical drive is never touched.
pub(super) fn local_file(path: &str) -> bool {
    let Some(root) = local_root(path) else { return false };
    // SAFETY: `root` is a terminated "X:\" string that outlives the call; nothing is opened.
    if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } != DRIVE_FIXED {
        return false;
    }
    let p = wide(path);
    // SAFETY: `p` is terminated and outlives the call, which only reads attributes.
    let attrs = unsafe { GetFileAttributesW(PCWSTR(p.as_ptr())) };
    attrs != INVALID_FILE_ATTRIBUTES && attrs & (FILE_ATTRIBUTE_DIRECTORY.0 | FILE_ATTRIBUTE_DEVICE.0) == 0
}

/// The terminated drive root ("C:\") of a plain drive-letter path, with no stream or other
/// colon after the drive.
fn local_root(path: &str) -> Option<[u16; 4]> {
    let b = path.as_bytes();
    let d = *b.first().filter(|c| c.is_ascii_alphabetic())?;
    let plain = b.get(1) == Some(&b':') && matches!(b.get(2), Some(b'\\' | b'/')) && !b[2..].contains(&b':');
    plain.then_some([d.into(), 58, 92, 0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_drive_letter_paths_have_a_root() {
        assert_eq!(local_root(r"C:\x.txt"), Some([67, 58, 92, 0]));
        assert_eq!(local_root(r"\\server\share\x.txt"), None);
        assert_eq!(local_root(r"\\?\C:\x.txt"), None);
        assert_eq!(local_root(r"\\.\C:"), None);
        assert_eq!(local_root("C:x"), None);
        assert_eq!(local_root(r"C:\x.txt:secret"), None);
    }

    #[test]
    fn only_existing_local_files_are_listed() {
        assert!(!local_file(r"\\server\share\report.docx"));
        assert!(!local_file(r"\\?\C:\Windows\notepad.exe"));
        assert!(!local_file(env!("CARGO_MANIFEST_DIR")), "a folder");
        assert!(local_file(concat!(env!("CARGO_MANIFEST_DIR"), r"\Cargo.toml")));
        assert!(!local_file(concat!(env!("CARGO_MANIFEST_DIR"), r"\no such file.txt")));
    }
}
