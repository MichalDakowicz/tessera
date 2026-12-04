use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DEVICE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
    FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT, INVALID_FILE_ATTRIBUTES,
};

use std::path::Path;

use crate::cfg::path_probe::{is_plain_drive_path, prefixes};

pub(super) fn local_data(attrs: u32) -> bool {
    let excluded = FILE_ATTRIBUTE_DEVICE
        | FILE_ATTRIBUTE_REPARSE_POINT
        | FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    attrs != INVALID_FILE_ATTRIBUTES && attrs & excluded.0 == 0
}

/// Validate the entire spelling before any probe, then walk directories from the root down.
/// The metadata reader must inspect each entry itself without following a reparse point.
pub(super) fn checked<'a>(
    path: &'a str,
    fixed: impl FnOnce(&str) -> bool,
    mut attrs: impl FnMut(&str) -> u32,
    cancelled: &impl Fn() -> bool,
) -> Option<&'a Path> {
    if cancelled() || !is_plain_drive_path(path) {
        return None;
    }
    let root = &path[..3];
    let tail = &path[3..];
    let path = &path[..3 + tail.strip_suffix(['\\', '/']).unwrap_or(tail).len()];
    let parts = if tail.is_empty() { Vec::new() } else { prefixes(path)? };
    if !fixed(root) {
        return None;
    }
    std::iter::once(root)
        .chain(parts)
        .all(|part| {
            if cancelled() {
                return false;
            }
            let attrs = attrs(part);
            local_data(attrs) && attrs & FILE_ATTRIBUTE_DIRECTORY.0 != 0
        })
        .then(|| Path::new(path))
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    const DIR: u32 = FILE_ATTRIBUTE_DIRECTORY.0;

    #[test]
    fn rejects_unsupported_paths_before_metadata_reads() {
        for path in [
            r"\\server\share",
            r"\\?\C:\folder",
            r"\\.\C:\folder",
            r"C:relative",
            r"C:\a\..\b",
            r"C:\a\*",
            r"C:\a:stream",
        ] {
            assert!(checked(path, |_| panic!("drive lookup: {path}"), |_| panic!("file probe: {path}"), &|| false)
                .is_none());
        }
        assert!(checked(r"Z:\folder", |_| false, |_| panic!("nonlocal probe"), &|| false).is_none());
    }

    #[test]
    fn accepts_fixed_roots_and_checks_every_directory_in_order() {
        let seen = RefCell::new(Vec::new());
        let probe = |part: &str| {
            seen.borrow_mut().push(part.to_owned());
            DIR
        };
        assert_eq!(checked(r"C:\", |root| root == r"C:\", probe, &|| false), Some(Path::new(r"C:\")));
        assert_eq!(checked(r"C:\a\b\", |root| root == r"C:\", probe, &|| false), Some(Path::new(r"C:\a\b")));
        assert_eq!(*seen.borrow(), [r"C:\", r"C:\", r"C:\a", r"C:\a\b"]);
    }

    #[test]
    fn stops_at_unsafe_or_unavailable_metadata() {
        for attrs in [
            FILE_ATTRIBUTE_DEVICE,
            FILE_ATTRIBUTE_OFFLINE,
            FILE_ATTRIBUTE_RECALL_ON_OPEN,
            FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
            FILE_ATTRIBUTE_REPARSE_POINT,
        ]
        .map(|a| a.0 | DIR)
        .into_iter()
        .chain([0, INVALID_FILE_ATTRIBUTES])
        {
            let probe = |part: &str| match part {
                r"C:\" => DIR,
                r"C:\a" => attrs,
                _ => panic!("read past unsupported directory: {part}"),
            };
            assert!(checked(r"C:\a\b", |_| true, probe, &|| false).is_none());
        }
    }

    #[test]
    fn cancellation_stops_further_probes() {
        let cancelled = Cell::new(false);
        let probe = |part: &str| {
            assert_eq!(part, r"C:\");
            cancelled.set(true);
            DIR
        };
        assert!(checked(r"C:\a\b", |_| true, probe, &|| cancelled.get()).is_none());
    }
}
