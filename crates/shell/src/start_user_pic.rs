//! The account picture file, read on the Start scan thread. Windows keeps its paths under
//! `HKLM\...\AccountPicture\Users\<SID>`, the files Settings writes to
//! `%PUBLIC%\AccountPictures\<SID>`. Only plain drive-letter paths on a local fixed drive whose
//! folders and file are not reparse points (junctions, symlinks) are opened, and the read
//! happens off the UI thread, so a path that still reaches a network share cannot stall the
//! menu. The bytes go back through the scan slot and are decoded on the UI thread.

use super::*;
use std::io::Read;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use windows::core::PWSTR;
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::Storage::FileSystem::{
    GetDriveTypeW, GetFileAttributesW, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
    INVALID_FILE_ATTRIBUTES,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows::Win32::System::WindowsProgramming::DRIVE_FIXED;

/// The sizes Windows saves the account picture in, as `Image<n>` values.
const SIZES: [i32; 11] = [32, 40, 48, 64, 96, 192, 208, 240, 424, 448, 1080];

/// The largest picture file read. Windows saves at most 1080 px, well under this.
const MAX_BYTES: u64 = 4 << 20;

/// The saved sizes to try for an avatar `px` wide, best first: the smallest at least that big
/// (the least decoding with no upscaling), the larger ones next in case a file is missing, then
/// the smaller ones from the largest down, scaled up.
fn sizes_for(px: i32) -> impl Iterator<Item = i32> {
    let first = SIZES.iter().position(|&n| n >= px).unwrap_or(SIZES.len());
    SIZES[first..].iter().chain(SIZES[..first].iter().rev()).copied()
}

/// The terminated drive root ("C:\") of `path` when it is a plain drive-letter path, the only
/// kind opened: UNC, `\\?\` and device paths can reach a network share.
fn drive_root(path: &[u16]) -> Option<[u16; 4]> {
    let ch = |i: usize| path.get(i).and_then(|&c| u8::try_from(c).ok());
    let d = ch(0).filter(u8::is_ascii_alphabetic)?;
    (ch(1) == Some(b':') && matches!(ch(2), Some(b'\\' | b'/'))).then_some([d.into(), 58, 92, 0])
}

/// The end of each prefix of the drive-letter `path` below its root, shortest first: "C:\a",
/// "C:\a\b", then the whole path. Empty components (doubled or trailing separators) are skipped.
fn prefixes(path: &[u16]) -> Vec<usize> {
    let sep = |c: u16| c == u16::from(b'\\') || c == u16::from(b'/');
    let mut ends = Vec::new();
    for i in 3..=path.len() {
        if (i == path.len() || sep(path[i])) && !sep(path[i - 1]) {
            ends.push(i);
        }
    }
    ends
}

/// Whether the picture at `path` (unterminated) is safe to open: on a local fixed drive, and
/// neither the file nor any folder on the way to it is a reparse point. Checked from the root
/// down, so each check only walks folders already found plain. Best effort: the folders could
/// change before the file is opened.
unsafe fn is_plain_local(path: &[u16]) -> bool {
    let Some(root) = drive_root(path) else { return false };
    // SAFETY: `root` is a terminated "X:\" string that outlives the call; no file is opened.
    if GetDriveTypeW(PCWSTR(root.as_ptr())) != DRIVE_FIXED {
        return false;
    }
    prefixes(path).into_iter().all(|end| {
        let part: Vec<u16> = path[..end].iter().copied().chain([0]).collect();
        // SAFETY: `part` is terminated and outlives the call, which opens no file.
        let attrs = GetFileAttributesW(PCWSTR(part.as_ptr()));
        attrs != INVALID_FILE_ATTRIBUTES && attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0
    })
}

/// The bytes of the best saved account picture for an avatar `px` wide, or `None` when there
/// is none that passes `is_plain_local` and reads. Scan thread only: this opens files.
pub(super) fn read(px: i32, cancelled: impl Fn() -> bool) -> Option<Vec<u8>> {
    // SAFETY: plain token, registry and attribute calls on buffers that outlive them.
    let sid = unsafe { sid() }?;
    let key = wide(&format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\{sid}"));
    sizes_for(px).take_while(|_| !cancelled()).find_map(|n| {
        let path = unsafe { reg_sz(&key, &wide(&format!("Image{n}"))) }?;
        let path = &path[..path.iter().position(|&c| c == 0).unwrap_or(path.len())];
        unsafe { is_plain_local(path) }.then(|| read_file(path)).flatten()
    })
}

/// The whole file at `path`, up to `MAX_BYTES`. A reparse point that appeared since the check
/// is opened as itself, not followed.
fn read_file(path: &[u16]) -> Option<Vec<u8>> {
    let mut f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(std::ffi::OsString::from_wide(path))
        .ok()?;
    let len = f.metadata().ok()?.len();
    if len == 0 || len > MAX_BYTES {
        return None;
    }
    let mut bytes = Vec::with_capacity(len as usize);
    f.by_ref().take(MAX_BYTES).read_to_end(&mut bytes).ok()?;
    (!bytes.is_empty()).then_some(bytes)
}

/// A `REG_SZ` from HKLM, terminated; `None` when it is missing or longer than a path.
unsafe fn reg_sz(key: &[u16], value: &[u16]) -> Option<Vec<u16>> {
    let mut buf = vec![0u16; 1024];
    let mut n = (buf.len() * 2) as u32;
    // SAFETY: both names are terminated; `buf` is `n` bytes and outlives the call.
    let rc = RegGetValueW(
        HKEY_LOCAL_MACHINE,
        PCWSTR(key.as_ptr()),
        PCWSTR(value.as_ptr()),
        RRF_RT_REG_SZ,
        None,
        Some(buf.as_mut_ptr() as *mut c_void),
        Some(&mut n),
    );
    (rc.0 == 0 && n >= 4).then_some(buf)
}

/// This process's user SID as a string ("S-1-5-21-...").
unsafe fn sid() -> Option<String> {
    let mut tok = HANDLE::default();
    OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok).ok()?;
    // TOKEN_USER plus its SID: well under 128 bytes; u64 keeps the buffer aligned.
    let mut buf = [0u64; 32];
    let mut len = 0u32;
    let size = std::mem::size_of_val(&buf) as u32;
    let got = GetTokenInformation(tok, TokenUser, Some(buf.as_mut_ptr() as *mut c_void), size, &mut len);
    let _ = CloseHandle(tok);
    got.ok()?;
    // SAFETY: the call filled `buf` with a TOKEN_USER whose SID pointer points into `buf`.
    let user = &*(buf.as_ptr() as *const TOKEN_USER);
    let mut s = PWSTR::null();
    ConvertSidToStringSidW(user.User.Sid, &mut s).ok()?;
    let out = s.to_string().ok();
    // SAFETY: ConvertSidToStringSidW allocated `s` with LocalAlloc; freed once here.
    let _ = LocalFree(Some(HLOCAL(s.0 as *mut c_void)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(px: i32) -> Vec<i32> {
        sizes_for(px).collect()
    }

    #[test]
    fn picture_sizes_start_at_the_smallest_big_enough() {
        assert_eq!(order(32)[0], 32);
        assert_eq!(order(41)[0], 48);
        assert_eq!(order(1), SIZES);
        assert_eq!(order(100).len(), SIZES.len());
    }

    #[test]
    fn picture_sizes_fall_back_to_the_largest_smaller_one() {
        // 125 %: a 40 px avatar. Larger files next, then the 32 px one rather than initials.
        assert_eq!(order(40), [40, 48, 64, 96, 192, 208, 240, 424, 448, 1080, 32]);
        assert_eq!(order(50), [64, 96, 192, 208, 240, 424, 448, 1080, 48, 40, 32]);
        // Larger than any saved size: the largest first, scaled up.
        assert_eq!(order(2000), [1080, 448, 424, 240, 208, 192, 96, 64, 48, 40, 32]);
    }

    #[test]
    fn only_drive_letter_paths_are_opened() {
        let root = |p: &str| drive_root(&wide(p));
        assert_eq!(root(r"C:\Users\Public\AccountPictures\a.jpg"), Some([67, 58, 92, 0]));
        assert_eq!(root("d:/pics/a.png"), Some([100, 58, 92, 0]));
        assert_eq!(root(r"\\server\share\a.jpg"), None);
        assert_eq!(root(r"\\?\UNC\server\share\a.jpg"), None);
        assert_eq!(root(r"\\?\C:\a.jpg"), None);
        assert_eq!(root(r"\\.\PhysicalDrive0"), None);
        assert_eq!(root(r"\??\C:\a.jpg"), None);
        assert_eq!(root("C:a.jpg"), None);
        assert_eq!(root(r"1:\a.jpg"), None);
        assert_eq!(root("Ą:\\a.jpg"), None);
        assert_eq!(root(""), None);
    }

    fn parts(p: &str) -> Vec<String> {
        let w: Vec<u16> = p.encode_utf16().collect();
        prefixes(&w).into_iter().map(|end| String::from_utf16_lossy(&w[..end])).collect()
    }

    #[test]
    fn every_folder_and_the_file_are_checked_root_first() {
        assert_eq!(parts(r"C:\Users\Public\a.jpg"), [r"C:\Users", r"C:\Users\Public", r"C:\Users\Public\a.jpg"]);
        assert_eq!(parts("C:/a//b/"), ["C:/a", "C:/a//b"]);
        assert_eq!(parts(r"C:\a.jpg"), [r"C:\a.jpg"]);
        assert!(parts(r"C:\").is_empty());
    }
}
