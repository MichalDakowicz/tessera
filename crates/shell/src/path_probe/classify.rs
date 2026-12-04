use windows::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOTE};

use super::drive_index;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Fixed,
    Network,
    Other,
}

pub(super) fn classify(path: &str, drive_type: impl FnOnce(usize) -> u32) -> Kind {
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
