//! Classify file paths using the DOS device map without opening a drive.

use std::path::Path;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, NTSTATUS};
use windows::Win32::Storage::FileSystem::{
    QueryDosDeviceW, FILE_ATTRIBUTE_DEVICE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    INVALID_FILE_ATTRIBUTES,
};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOTE, DRIVE_UNKNOWN};

// ProcessDeviceMap (23), PROCESS_DEVICEMAP_INFORMATION.Query from ntpsapi.h.
const PROCESS_DEVICE_MAP: u32 = 23;
const DOSDEVICE_DRIVE_CALCULATE: u32 = 1;
const IO_REPARSE_TAG_APPEXECLINK: u32 = 0x8000_001B;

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

    fn mapped_type(&self, index: usize) -> u32 {
        if self.letters & (1 << index) != 0 {
            self.types[index].into()
        } else {
            DRIVE_UNKNOWN
        }
    }

    fn drive_type(&self, index: usize, subst: impl FnOnce(usize) -> Option<usize>) -> u32 {
        match self.mapped_type(index) {
            DOSDEVICE_DRIVE_CALCULATE => match subst(index) {
                Some(target) if self.mapped_type(target) == DRIVE_FIXED => DRIVE_FIXED,
                _ => DRIVE_UNKNOWN,
            },
            kind => kind,
        }
    }
}

fn subst_drive(index: usize) -> Option<usize> {
    let name = [u16::from(b'A' + index as u8), u16::from(b':'), 0];
    let mut target = [0; 1024];
    // SAFETY: name is NUL-terminated and target is writable. This queries only the DOS device map.
    let len = unsafe { QueryDosDeviceW(PCWSTR(name.as_ptr()), Some(&mut target)) };
    subst_target(target.get(..len as usize)?)
}

fn subst_target(targets: &[u16]) -> Option<usize> {
    // The first string is the current mapping; any following strings are older mappings.
    let target = &targets[..targets.iter().position(|&unit| unit == 0)?];
    let [92, 63, 63, 92, letter, 58, 92, ..] = target else { return None };
    drive_index(u8::try_from(*letter).ok()?)
}

fn drive_index(letter: u8) -> Option<usize> {
    letter.is_ascii_alphabetic().then(|| usize::from(letter.to_ascii_uppercase() - b'A'))
}

#[derive(Debug, PartialEq, Eq)]
enum Kind {
    Fixed,
    Network,
    Other,
}

fn drive_type(index: usize) -> u32 {
    DriveMap::read().drive_type(index, subst_drive)
}

/// Only an absolute path on a fixed drive can be passed to file-backed icon extraction.
pub(crate) fn is_fixed(path: &Path) -> bool {
    classify(&path.to_string_lossy(), drive_type) == Kind::Fixed
}

/// A SUBST alias could conceal unchecked parent folders, so require a direct drive mapping.
pub(crate) fn is_direct_fixed(path: &str) -> bool {
    classify(path, |index| DriveMap::read().mapped_type(index)) == Kind::Fixed
}

pub(super) fn is_bare(path: &str) -> bool {
    let p = Path::new(path);
    valid_component(path) && p.file_name() == Some(p.as_os_str())
}

/// A PATH candidate may be an app execution alias, with no reparses above it.
pub(super) fn is_plain_file(path: &Path) -> bool {
    is_plain_file_with(&path.to_string_lossy(), drive_type, super::attrs_of, super::tag_of)
}

fn is_plain_file_with(
    path: &str,
    drive_type: impl FnOnce(usize) -> u32,
    attrs: impl Fn(&str) -> u32,
    tag: impl Fn(&str) -> Option<u32>,
) -> bool {
    is_plain_drive_path(path)
        && classify(path, drive_type) == Kind::Fixed
        && file_chain(path, attrs, |part| part == path && tag(part) == Some(IO_REPARSE_TAG_APPEXECLINK))
}

/// A plain absolute drive-letter path with no alternate data stream.
pub(crate) fn is_plain_drive_path(path: &str) -> bool {
    matches!(path.as_bytes(), [d, b':', b'\\' | b'/', rest @ ..] if d.is_ascii_alphabetic() && !rest.contains(&b':'))
}

fn valid_component(part: &str) -> bool {
    !part.is_empty() && !part.ends_with([' ', '.']) && !part.contains(['\0', '*', '?', '<', '>', '"', ':', '|'])
}

/// Each component of a plain drive-letter path, from the first folder down to the file.
/// Reject ambiguous components and wildcards before looking up any attributes.
pub(crate) fn prefixes(path: &str) -> Option<Vec<&str>> {
    let rest = path.get(3..)?;
    let mut out = Vec::new();
    let mut end = 3;
    for part in rest.split(['\\', '/']) {
        if !valid_component(part) {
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
    if path.as_bytes().contains(&0) {
        return Kind::Other;
    }
    let sep = |c: u8| matches!(c, b'\\' | b'/');
    let (suffix, device) = match path.as_bytes() {
        [b'\\', b'\\', marker @ (b'?' | b'.'), b'\\', ..] => {
            let suffix = &path[4..];
            if *marker == b'?' && (suffix.contains('/') || suffix.split('\\').any(|part| part == "..")) {
                return Kind::Other;
            }
            (suffix, *marker == b'.')
        }
        [a, b, b'?' | b'.', c, ..] if sep(*a) && sep(*b) && sep(*c) => return Kind::Other,
        [a, b, ..] if sep(*a) && sep(*b) => return Kind::Network,
        _ => (path, false),
    };
    match suffix.as_bytes() {
        [u, n, c, b'\\', ..] if path.starts_with(r"\\") && [*u, *n, *c].eq_ignore_ascii_case(b"UNC") => Kind::Network,
        [letter, b':', rest @ ..] => match drive_index(*letter).map(drive_type) {
            Some(DRIVE_REMOTE) => Kind::Network,
            Some(DRIVE_FIXED) if !device && rest.first().is_some_and(|c| sep(*c)) => Kind::Fixed,
            _ => Kind::Other,
        },
        _ => Kind::Other,
    }
}

#[cfg(test)]
pub(crate) fn is_network_with(path: &str, drive_type: impl FnOnce([u16; 4]) -> u32) -> bool {
    classify(path, |index| drive_type([u16::from(b'A' + index as u8), 58, 92, 0])) == Kind::Network
}

#[cfg(test)]
#[path = "path_probe_tests.rs"]
mod tests;
