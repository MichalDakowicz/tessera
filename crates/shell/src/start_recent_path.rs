//! Whether a recent file's path is safe to touch: a plain drive-letter path on a local fixed
//! drive, with no reparse point (symbolic link, junction, mount point, cloud placeholder) on the
//! file or any folder above it, so nothing can redirect it to a share or a device. Only
//! attributes are read, each component from the root down, and nothing is ever opened.

use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    GetDriveTypeW, GetFileAttributesW, FILE_ATTRIBUTE_DEVICE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    INVALID_FILE_ATTRIBUTES,
};
use windows::Win32::System::WindowsProgramming::DRIVE_FIXED;

use super::wide;

/// Whether `path` is an existing file (not a folder or device) on a local fixed drive, reached
/// without a reparse point. A share, a `\\?\` or `\\.\` path, a mapped network drive, or a
/// removable or optical drive is rejected before any of its components is looked at.
pub(super) fn local_file(path: &str) -> bool {
    let Some(root) = local_root(path) else { return false };
    // SAFETY: `root` is a terminated "X:\" string that outlives the call; nothing is opened.
    if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } != DRIVE_FIXED {
        return false;
    }
    chain_ok(path, |p| {
        let w = wide(p);
        // SAFETY: `w` is terminated and outlives the call. `GetFileAttributesW` reports a link's
        // own attributes and does not follow the last component; every component above it was
        // already checked not to be a reparse point.
        unsafe { GetFileAttributesW(PCWSTR(w.as_ptr())) }
    })
}

/// Whether every component of `path` below its root, read in order with `attrs`, is a plain
/// folder and the last one a plain file. Stops at the first failure, so nothing past a reparse
/// point is ever looked up.
fn chain_ok(path: &str, attrs: impl Fn(&str) -> u32) -> bool {
    let Some(parts) = prefixes(path) else { return false };
    let last = parts.len().saturating_sub(1);
    !parts.is_empty()
        && parts.iter().enumerate().all(|(i, p)| {
            let a = attrs(p);
            let dir = a & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
            a != INVALID_FILE_ATTRIBUTES
                && a & (FILE_ATTRIBUTE_REPARSE_POINT.0 | FILE_ATTRIBUTE_DEVICE.0) == 0
                && dir == (i < last)
        })
}

/// Each path from the first folder down to the file itself ("C:\a", "C:\a\b", "C:\a\b\c.txt").
/// `None` for an empty, "." or ".." component, which could step around a checked folder.
fn prefixes(path: &str) -> Option<Vec<&str>> {
    let rest = path.get(3..)?;
    let mut out = Vec::new();
    let mut end = 3;
    for part in rest.split(['\\', '/']) {
        if part.is_empty() || part == "." || part == ".." {
            return None;
        }
        end += part.len();
        out.push(&path[..end]);
        end += 1;
    }
    Some(out)
}

/// The terminated drive root ("C:\") of a plain drive-letter path, with no stream or other
/// colon after the drive.
pub(super) fn local_root(path: &str) -> Option<[u16; 4]> {
    let b = path.as_bytes();
    let d = *b.first().filter(|c| c.is_ascii_alphabetic())?;
    let plain = b.get(1) == Some(&b':') && matches!(b.get(2), Some(b'\\' | b'/')) && !b[2..].contains(&b':');
    plain.then_some([d.into(), 58, 92, 0])
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIR: u32 = FILE_ATTRIBUTE_DIRECTORY.0;
    const LINK: u32 = FILE_ATTRIBUTE_REPARSE_POINT.0;
    const FILE: u32 = 0x80;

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
    fn components_are_walked_from_the_root_down() {
        assert_eq!(prefixes(r"C:\a\b/c.txt"), Some(vec![r"C:\a", r"C:\a\b", r"C:\a\b/c.txt"]));
        assert_eq!(prefixes(r"C:\a\..\b.txt"), None);
        assert_eq!(prefixes(r"C:\a\.\b.txt"), None);
        assert_eq!(prefixes(r"C:\a\\b.txt"), None);
        assert_eq!(prefixes(r"C:\"), None);
    }

    #[test]
    fn a_reparse_point_anywhere_on_the_path_is_rejected() {
        let walk = |link: &'static str| {
            move |p: &str| match p {
                p if p == link => LINK | if p.ends_with(".txt") { FILE } else { DIR },
                p if p.ends_with(".txt") => FILE,
                _ => DIR,
            }
        };
        assert!(chain_ok(r"C:\a\b\c.txt", walk("none")));
        assert!(!chain_ok(r"C:\a\b\c.txt", walk(r"C:\a")), "a junction high up");
        assert!(!chain_ok(r"C:\a\b\c.txt", walk(r"C:\a\b")), "a symlinked folder");
        assert!(!chain_ok(r"C:\a\b\c.txt", walk(r"C:\a\b\c.txt")), "a symlinked file");
    }

    #[test]
    fn nothing_past_a_reparse_point_is_looked_up() {
        let seen = std::cell::RefCell::new(Vec::new());
        let attrs = |p: &str| {
            seen.borrow_mut().push(p.to_owned());
            if p == r"C:\a" {
                DIR | LINK
            } else {
                DIR
            }
        };
        assert!(!chain_ok(r"C:\a\b\c.txt", attrs));
        assert_eq!(*seen.borrow(), vec![r"C:\a".to_owned()]);
    }

    #[test]
    fn folders_and_missing_files_are_not_files() {
        assert!(!chain_ok(r"C:\a\b", |_| DIR), "a folder");
        assert!(!chain_ok(r"C:\a\b.txt", |p| if p.ends_with(".txt") { INVALID_FILE_ATTRIBUTES } else { DIR }));
        assert!(!chain_ok(r"C:\a.txt\b.txt", |_| FILE), "a file used as a folder");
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
