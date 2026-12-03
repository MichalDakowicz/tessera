//! Classify file paths using the DOS device map without opening a drive.

use std::path::Path;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, NTSTATUS};
use windows::Win32::Storage::FileSystem::{
    GetFileAttributesW, FILE_ATTRIBUTE_DEVICE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    INVALID_FILE_ATTRIBUTES,
};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOTE, DRIVE_UNKNOWN};

// ProcessDeviceMap (23), PROCESS_DEVICEMAP_INFORMATION.Query from ntpsapi.h.
const PROCESS_DEVICE_MAP: u32 = 23;

#[derive(Default)]
#[repr(C)]
struct DriveMap {
    letters: u32,
    types: [u8; 32],
}

#[link(name = "ntdll")]
// SAFETY: this is the system ABI for NtQueryInformationProcess.
unsafe extern "system" {
    fn NtQueryInformationProcess(
        process: HANDLE,
        class: u32,
        info: *mut std::ffi::c_void,
        len: u32,
        returned: *mut u32,
    ) -> NTSTATUS;
}

impl DriveMap {
    fn read() -> Self {
        let mut map = Self::default();
        // SAFETY: ProcessDeviceMap accepts a writable Query buffer of this size. The
        // process pseudo-handle needs no close. This reads the map without opening a
        // drive, unlike the fallback in GetDriveTypeW for an unmapped letter.
        let status = unsafe {
            NtQueryInformationProcess(
                GetCurrentProcess(),
                PROCESS_DEVICE_MAP,
                std::ptr::from_mut(&mut map).cast(),
                std::mem::size_of::<Self>() as u32,
                std::ptr::null_mut(),
            )
        };
        if status.is_ok() {
            map
        } else {
            Self::default()
        }
    }

    fn drive_type(&self, index: usize) -> u32 {
        if self.letters & (1 << index) != 0 {
            self.types[index].into()
        } else {
            DRIVE_UNKNOWN
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Kind {
    Fixed,
    Network,
    Bare,
    Other,
}

/// Only an absolute path on a fixed drive can be passed to file-backed icon extraction.
pub(crate) fn is_fixed(path: &Path) -> bool {
    classify(&path.to_string_lossy(), |index| DriveMap::read().drive_type(index)) == Kind::Fixed
}

pub(super) fn is_bare(path: &str) -> bool {
    let p = Path::new(path);
    !path.as_bytes().contains(&0) && p.file_name() == Some(p.as_os_str())
}

/// A PATH candidate must be reached without crossing a reparse point.
pub(super) fn is_plain_file(path: &str) -> bool {
    is_plain_drive_path(path) && is_fixed(Path::new(path)) && file_chain(path, attrs_of, |_| false)
}

/// A plain absolute drive-letter path with no alternate data stream.
pub(crate) fn is_plain_drive_path(path: &str) -> bool {
    matches!(path.as_bytes(), [d, b':', b'\\' | b'/', rest @ ..] if d.is_ascii_alphabetic() && !rest.contains(&b':'))
}

/// The component's own attributes, without following a reparse point at the last component.
pub(crate) fn attrs_of(path: &str) -> u32 {
    let w = super::wide(path);
    // SAFETY: the terminated buffer outlives the call. file_chain checks each parent first.
    unsafe { GetFileAttributesW(PCWSTR(w.as_ptr())) }
}

/// Each component of a plain drive-letter path, from the first folder down to the file.
/// Reject ambiguous components and wildcards before looking up any attributes.
pub(crate) fn prefixes(path: &str) -> Option<Vec<&str>> {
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

/// Walk a plain drive-letter path already checked as fixed. Stop at any failure or reparse
/// point that the caller did not allow.
pub(crate) fn file_chain(path: &str, attrs: impl Fn(&str) -> u32, mut allow_reparse: impl FnMut(&str) -> bool) -> bool {
    let Some(parts) = prefixes(path) else { return false };
    parts.iter().enumerate().all(|(i, p)| {
        let a = attrs(p);
        a != INVALID_FILE_ATTRIBUTES
            && a & FILE_ATTRIBUTE_DEVICE.0 == 0
            && (a & FILE_ATTRIBUTE_DIRECTORY.0 != 0) == (i + 1 < parts.len())
            && (a & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 || allow_reparse(p))
    })
}

fn classify(path: &str, drive_type: impl FnOnce(usize) -> u32) -> Kind {
    let b = path.as_bytes();
    if b.contains(&0) {
        return Kind::Other;
    }
    let sep = |c: u8| matches!(c, b'\\' | b'/');
    let (b, device) = match b {
        [a, b, marker @ (b'?' | b'.'), c, rest @ ..] if sep(*a) && sep(*b) && sep(*c) => {
            if matches!(rest, [u, n, c, slash, ..] if [*u, *n, *c].eq_ignore_ascii_case(b"UNC") && sep(*slash)) {
                return Kind::Network;
            }
            (rest, *marker == b'.')
        }
        [a, b, ..] if sep(*a) && sep(*b) => return Kind::Network,
        _ => (b, false),
    };
    if let [letter, b':', rest @ ..] = b {
        if letter.is_ascii_alphabetic() {
            let index = usize::from(letter.to_ascii_uppercase() - b'A');
            return match drive_type(index) {
                DRIVE_REMOTE => Kind::Network,
                DRIVE_FIXED if !device && rest.first().is_some_and(|c| sep(*c)) => Kind::Fixed,
                _ => Kind::Other,
            };
        }
    }
    if is_bare(path) {
        Kind::Bare
    } else {
        Kind::Other
    }
}

#[cfg(test)]
pub(crate) fn is_network_with(path: &str, drive_type: impl FnOnce([u16; 4]) -> u32) -> bool {
    classify(path, |index| drive_type([u16::from(b'A' + index as u8), 58, 92, 0])) == Kind::Network
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::WindowsProgramming::{DRIVE_NO_ROOT_DIR, DRIVE_REMOVABLE};

    #[test]
    fn unc_and_relative_paths_do_not_query_the_drive_map() {
        let no_drive = |_| panic!("no drive should be queried");
        for path in [r"\\server\share\app.exe ", "//server/share/app.exe", r"\\?\UNC\server\share\app.exe"] {
            assert_eq!(classify(path, no_drive), Kind::Network, "{path}");
        }
        assert_eq!(classify("notepad.exe  ", no_drive), Kind::Bare);
        for path in [r".\notepad.exe", r"\notepad.exe", r"\\?\Volume{1234}\app.exe", "C:\0\\app.exe"] {
            assert_eq!(classify(path, no_drive), Kind::Other, "{path}");
        }
    }

    #[test]
    fn only_mapped_fixed_drives_allow_extraction() {
        let mut map = DriveMap { letters: 0b111100 | (1 << 25), ..Default::default() };
        map.types[2] = DRIVE_FIXED as u8;
        map.types[3] = DRIVE_NO_ROOT_DIR as u8;
        map.types[5] = DRIVE_REMOVABLE as u8;
        map.types[6] = DRIVE_FIXED as u8; // No map bit set.
        map.types[25] = DRIVE_REMOTE as u8;
        let kind = |path| classify(path, |index| map.drive_type(index));
        for path in [r"C:\app.exe ", r"\\?\C:\app.exe", "c:/app.exe"] {
            assert_eq!(kind(path), Kind::Fixed, "{path}");
        }
        for path in [r"Z:\app.exe", r"\\?\z:\app.exe", "Z:app.exe"] {
            assert_eq!(kind(path), Kind::Network, "{path}");
        }
        for path in ["C:app.exe", r"\\.\C:\app.exe", r"D:\app.exe", r"E:\app.exe", r"F:\app.exe", r"G:\app.exe"] {
            assert_eq!(kind(path), Kind::Other, "{path}");
        }
    }
}
