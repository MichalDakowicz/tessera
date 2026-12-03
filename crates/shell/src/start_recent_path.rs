//! Whether a recent file's path is safe to touch: a plain drive-letter path on a local fixed
//! drive, with no reparse point that could redirect it (symbolic link, junction, mount point) on
//! the file or any folder above it, so nothing can lead to a share or a device. Cloud files
//! (OneDrive placeholders, `IO_REPARSE_TAG_CLOUD*`) are the one reparse point allowed: they are
//! never opened, so nothing downloads them. Only attributes and directory entries are read, each
//! component from the root down, and nothing is ever opened.

use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, GetDriveTypeW, GetFileAttributesW,
    FILE_ATTRIBUTE_DEVICE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FIND_FIRST_EX_FLAGS,
    INVALID_FILE_ATTRIBUTES, WIN32_FIND_DATAW,
};
use windows::Win32::System::WindowsProgramming::DRIVE_FIXED;

use super::wide;

/// `IO_REPARSE_TAG_CLOUD`; `IO_REPARSE_TAG_CLOUD_1` to `_F` set bits 12 to 15 of it.
const TAG_CLOUD: u32 = 0x9000_001A;
/// Clears the cloud tag's sub-type bits (`IO_REPARSE_TAG_CLOUD_MASK` is `0x0000F000`).
const TAG_CLOUD_MASK: u32 = 0xFFFF_0FFF;

/// What kind of local file a path reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Local {
    /// No reparse point anywhere on the path.
    Plain,
    /// A cloud file, or a file under a cloud folder: never opened, its icon is by extension.
    Cloud,
}

/// Whether `path` is an existing file (not a folder or device) on a local fixed drive, reached
/// without a redirecting reparse point (cloud files allowed). A share, a `\\?\` or `\\.\`
/// path, a mapped network drive, or a removable or optical drive is rejected before any of its
/// components is looked at.
pub(super) fn local_file(path: &str) -> bool {
    local(path).is_some()
}

/// What `local_file` checks, and whether a cloud reparse point was on the way.
pub(super) fn local(path: &str) -> Option<Local> {
    #[cfg(test)]
    let _timing = super::start_apps::profile::measure(super::start_apps::profile::Phase::RecentPath);
    let root = local_root(path)?;
    // SAFETY: `root` is a terminated "X:\" string that outlives the call; nothing is opened.
    if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } != DRIVE_FIXED {
        return None;
    }
    chain(path, attrs_of, tag_of)
}

/// The component's own attributes; a link's, not its target's.
fn attrs_of(p: &str) -> u32 {
    let w = wide(p);
    // SAFETY: `w` is terminated and outlives the call. `GetFileAttributesW` reports a link's own
    // attributes and does not follow the last component; every component above it was already
    // checked not to redirect.
    unsafe { GetFileAttributesW(PCWSTR(w.as_ptr())) }
}

/// The reparse tag of a component, read from its parent folder's directory entry, so the
/// component itself is not opened (a cloud file is not hydrated). `None` unless the entry still
/// says it is a reparse point, as `dwReserved0` holds the tag only then.
fn tag_of(p: &str) -> Option<u32> {
    let w = wide(p);
    let mut data = WIN32_FIND_DATAW::default();
    // SAFETY: `w` is terminated and outlives the call, `data` is a live WIN32_FIND_DATAW as the
    // basic info level expects, and the path has no wildcard (`prefixes` rejects them), so the
    // search matches this one entry. The handle is closed before returning.
    let found = unsafe {
        let h = FindFirstFileExW(
            PCWSTR(w.as_ptr()),
            FindExInfoBasic,
            std::ptr::from_mut(&mut data).cast(),
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_FLAGS(0),
        )
        .ok()?;
        let _ = FindClose(h);
        data.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
    };
    found.then_some(data.dwReserved0)
}

/// Whether a reparse tag is a cloud files tag (`IO_REPARSE_TAG_CLOUD` or `_1` to `_F`).
fn cloud_tag(tag: u32) -> bool {
    tag & TAG_CLOUD_MASK == TAG_CLOUD
}

/// Whether every component of `path` below its root, read in order with `attrs`, is a folder
/// and the last one a file, none a device and any reparse point a cloud one (its tag read with
/// `tag`). Stops at the first failure, so nothing past a redirecting reparse point is ever
/// looked up.
fn chain(path: &str, attrs: impl Fn(&str) -> u32, tag: impl Fn(&str) -> Option<u32>) -> Option<Local> {
    let parts = prefixes(path)?;
    let last = parts.len().checked_sub(1)?;
    let mut kind = Local::Plain;
    for (i, p) in parts.iter().enumerate() {
        let a = attrs(p);
        let dir = a & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
        if a == INVALID_FILE_ATTRIBUTES || a & FILE_ATTRIBUTE_DEVICE.0 != 0 || dir != (i < last) {
            return None;
        }
        if a & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            if !tag(p).is_some_and(cloud_tag) {
                return None;
            }
            kind = Local::Cloud;
        }
    }
    Some(kind)
}

/// Each path from the first folder down to the file itself ("C:\a", "C:\a\b", "C:\a\b\c.txt").
/// `None` for an empty, "." or ".." component, which could step around a checked folder, or a
/// wildcard character, which would turn a directory lookup into a search.
fn prefixes(path: &str) -> Option<Vec<&str>> {
    let rest = path.get(3..)?;
    if rest.contains(['*', '?', '<', '>', '"']) {
        return None;
    }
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

    const SYMLINK: u32 = 0xA000_000C;
    const JUNCTION: u32 = 0xA000_0003;

    /// Attributes for a walk where only `link` is a reparse point.
    fn walk(link: &'static str) -> impl Fn(&str) -> u32 {
        move |p: &str| match p {
            p if p == link => LINK | if p.ends_with(".txt") { FILE } else { DIR },
            p if p.ends_with(".txt") => FILE,
            _ => DIR,
        }
    }

    fn tag(t: u32) -> impl Fn(&str) -> Option<u32> {
        move |_| Some(t)
    }

    #[test]
    fn only_cloud_reparse_tags_are_allowed() {
        assert!(cloud_tag(0x9000_001A), "IO_REPARSE_TAG_CLOUD");
        assert!(cloud_tag(0x9000_101A), "IO_REPARSE_TAG_CLOUD_1");
        assert!(cloud_tag(0x9000_F01A), "IO_REPARSE_TAG_CLOUD_F");
        assert!(!cloud_tag(SYMLINK));
        assert!(!cloud_tag(JUNCTION), "mount point or junction");
        assert!(!cloud_tag(0x8000_001B), "IO_REPARSE_TAG_APPEXECLINK");
        assert!(!cloud_tag(0x8000_0014), "IO_REPARSE_TAG_NFS");
        assert!(!cloud_tag(0x9000_001B), "a neighbour of the cloud tag");
        assert!(!cloud_tag(0x9001_001A), "bits outside the sub-type");
    }

    #[test]
    fn a_redirecting_reparse_point_anywhere_on_the_path_is_rejected() {
        let f = r"C:\a\b\c.txt";
        assert_eq!(chain(f, walk("none"), tag(SYMLINK)), Some(Local::Plain));
        assert_eq!(chain(f, walk(r"C:\a"), tag(JUNCTION)), None, "a junction high up");
        assert_eq!(chain(f, walk(r"C:\a\b"), tag(SYMLINK)), None, "a symlinked folder");
        assert_eq!(chain(f, walk(f), tag(SYMLINK)), None, "a symlinked file");
        assert_eq!(chain(f, walk(f), |_| None), None, "a tag that could not be read");
    }

    #[test]
    fn cloud_files_and_folders_are_kept_as_cloud() {
        let f = r"C:\a\b\c.txt";
        assert_eq!(chain(f, walk(f), tag(0x9000_601A)), Some(Local::Cloud), "a OneDrive placeholder");
        assert_eq!(chain(f, walk(r"C:\a\b"), tag(TAG_CLOUD)), Some(Local::Cloud), "a cloud folder");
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
        assert_eq!(chain(r"C:\a\b\c.txt", attrs, tag(JUNCTION)), None);
        assert_eq!(*seen.borrow(), vec![r"C:\a".to_owned()]);
    }

    #[test]
    fn tags_are_read_only_for_reparse_points() {
        let asked = std::cell::Cell::new(0);
        let count = |_: &str| {
            asked.set(asked.get() + 1);
            Some(SYMLINK)
        };
        assert_eq!(chain(r"C:\a\b\c.txt", walk("none"), count), Some(Local::Plain));
        assert_eq!(asked.get(), 0);
    }

    #[test]
    fn folders_and_missing_files_are_not_files() {
        let no_tag = |_: &str| None;
        assert_eq!(chain(r"C:\a\b", |_| DIR, no_tag), None, "a folder");
        let missing = |p: &str| if p.ends_with(".txt") { INVALID_FILE_ATTRIBUTES } else { DIR };
        assert_eq!(chain(r"C:\a\b.txt", missing, no_tag), None);
        assert_eq!(chain(r"C:\a.txt\b.txt", |_| FILE, no_tag), None, "a file used as a folder");
    }

    #[test]
    fn wildcards_never_reach_a_directory_search() {
        for p in [r"C:\a\*.txt", r"C:\a?\b.txt", r"C:\a\b<.txt", r"C:\a\b>.txt", r#"C:\a\b".txt"#] {
            assert_eq!(prefixes(p), None, "{p}");
        }
    }

    #[test]
    fn only_existing_local_files_are_listed() {
        assert!(!local_file(r"\\server\share\report.docx"));
        assert!(!local_file(r"\\?\C:\Windows\notepad.exe"));
        assert!(!local_file(env!("CARGO_MANIFEST_DIR")), "a folder");
        assert!(local_file(concat!(env!("CARGO_MANIFEST_DIR"), r"\Cargo.toml")));
        assert!(!local_file(concat!(env!("CARGO_MANIFEST_DIR"), r"\no such file.txt")));
        assert_eq!(local(concat!(env!("CARGO_MANIFEST_DIR"), r"\Cargo.toml")), Some(Local::Plain));
    }
}
