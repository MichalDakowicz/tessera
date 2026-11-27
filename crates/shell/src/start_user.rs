//! The account in the Start footer: the display name, its initials and the account picture.
//! Loaded when Start opens (one name lookup, one registry read, one small JPEG decode, all well
//! under a millisecond once warm) and dropped with the menu. The picture comes from the paths
//! Windows keeps under `HKLM\...\AccountPicture\Users\<SID>`, the files Settings writes to
//! `%PUBLIC%\AccountPictures\<SID>`. With no picture the footer draws the initials instead.

use super::*;
use windows::core::{s, PWSTR};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows::Win32::System::WindowsProgramming::GetUserNameW;

/// The signed-in account, for the open menu only.
pub(super) struct Account {
    pub(super) name: String,
    pub(super) initials: String,
    /// Width of `name` in the caption font, px.
    pub(super) name_w: i32,
    /// The account picture at the avatar size, clipped to a circle.
    pub(super) pic: Option<logo::Img>,
}

/// The sizes Windows saves the account picture in, as `Image<n>` values.
const SIZES: [i32; 11] = [32, 40, 48, 64, 96, 192, 208, 240, 424, 448, 1080];

/// The saved sizes to try for an avatar `px` wide: the smallest at least that big first (the
/// least decoding with no upscaling), then the larger ones in case a file is missing.
fn sizes_for(px: i32) -> &'static [i32] {
    let first = SIZES.iter().position(|&n| n >= px).unwrap_or(SIZES.len() - 1);
    &SIZES[first..]
}

/// Up to two initials, as Windows shows them: the first letter of the first and the last word.
/// Words that do not start with a letter or digit (a bracketed note, a dash) are skipped.
fn initials(name: &str) -> String {
    let mut words = name
        .split(|c: char| c.is_whitespace() || c == ',' || c == '\\' || c == '.')
        .filter_map(|w| w.chars().next())
        .filter(|c| c.is_alphanumeric());
    let first = words.next();
    let last = words.next_back();
    first.into_iter().chain(last).flat_map(char::to_uppercase).collect()
}

/// Look up the account: its name, initials and, at `px`, its picture. `font` measures the name.
///
/// # Safety
///
/// UI thread, GDI+ started; `font` is a live font or null. Nothing here pumps messages.
pub(super) unsafe fn load(px: i32, font: HFONT) -> Account {
    let name = display_name().or_else(|| login_name()).unwrap_or_default();
    let pic = sid().and_then(|sid| picture(&sid, px));
    Account { initials: initials(&name), name_w: wins::text_px(font, &name), name, pic }
}

/// The first saved picture that loads, scaled to `px` and clipped to a circle.
unsafe fn picture(sid: &str, px: i32) -> Option<logo::Img> {
    let key = wide(&format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\{sid}"));
    sizes_for(px).iter().find_map(|n| {
        let path = reg_sz(&key, &wide(&format!("Image{n}")))?;
        logo::circle_from_file(PCWSTR(path.as_ptr()), px)
    })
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

/// `GetUserNameExW(NameDisplay)` from secur32.dll, loaded from System32 only for this call so
/// the resident shell does not map it. `None` when the account has no display name.
unsafe fn display_name() -> Option<String> {
    const NAME_DISPLAY: i32 = 3;
    let lib = LoadLibraryExW(w!("secur32.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
    let name = GetProcAddress(lib, s!("GetUserNameExW")).and_then(|f| {
        // SAFETY: the export is `BOOLEAN SEC_ENTRY GetUserNameExW(EXTENDED_NAME_FORMAT, LPWSTR, PULONG)`.
        let f: unsafe extern "system" fn(i32, *mut u16, *mut u32) -> u8 = std::mem::transmute(f);
        let mut buf = [0u16; 256];
        let mut n = buf.len() as u32;
        (f(NAME_DISPLAY, buf.as_mut_ptr(), &mut n) != 0)
            .then(|| String::from_utf16_lossy(&buf[..(n as usize).min(255)]))
    });
    let _ = FreeLibrary(lib);
    name.filter(|n| !n.trim().is_empty())
}

/// The login name, `GetUserNameW`.
unsafe fn login_name() -> Option<String> {
    let mut buf = [0u16; 257];
    let mut n = buf.len() as u32;
    GetUserNameW(Some(PWSTR(buf.as_mut_ptr())), &mut n).ok()?;
    // `n` counts the terminator.
    Some(String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_take_first_and_last_words() {
        assert_eq!(initials("Ada Byron King"), "AK");
        assert_eq!(initials("ada"), "A");
        assert_eq!(initials("  Grace   Hopper "), "GH");
        assert_eq!(initials("Hopper, Grace"), "HG");
        assert_eq!(initials("Jan (admin)"), "J");
        assert_eq!(initials("łukasz żak"), "ŁŻ");
        assert_eq!(initials(""), "");
        assert_eq!(initials("- -"), "");
    }

    #[test]
    fn picture_sizes_start_at_the_smallest_big_enough() {
        assert_eq!(sizes_for(32)[0], 32);
        assert_eq!(sizes_for(40)[0], 40);
        assert_eq!(sizes_for(41)[0], 48);
        assert_eq!(sizes_for(1)[0], 32);
        assert_eq!(sizes_for(32).len(), SIZES.len());
        // Larger than any saved size: only the largest, scaled up.
        assert_eq!(sizes_for(2000), &[1080]);
    }
}
