//! The account in the Start footer: the display name, its initials and the account picture.
//! The name is looked up when Start opens (local, well under a millisecond) and dropped with
//! the menu. The picture file is read on the scan thread (`start_user_pic`) and decoded here
//! when its bytes arrive; until then, and when there is none, the footer draws the initials.

use super::*;
use windows::core::{s, PWSTR};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::WindowsProgramming::GetUserNameW;

/// The signed-in account, for the open menu only.
pub(super) struct Account {
    pub(super) name: String,
    pub(super) initials: String,
    /// Width of `name` in the caption font, px.
    pub(super) name_w: i32,
    /// The account picture at the avatar size, clipped to a circle, once the scan thread has
    /// read it.
    pub(super) pic: Option<logo::Ready>,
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

/// Look up the account's name and initials. `font` measures the name. The picture comes
/// later, through `set_picture`.
///
/// # Safety
///
/// UI thread; `font` is a live font or null. Nothing here pumps messages.
pub(super) unsafe fn load(font: HFONT) -> Account {
    let name = display_name().or_else(|| login_name()).unwrap_or_default();
    Account { initials: initials(&name), name_w: wins::text_px(font, &name), name, pic: None }
}

/// Decode the picture `bytes` the scan thread read into the open menu `hwnd`'s account at the
/// current avatar size, and repaint. Bytes that do not decode leave the initials.
///
/// # Safety
///
/// UI thread, GDI+ started, `hwnd` the live menu. No borrow is held on entry.
pub(super) unsafe fn set_picture(hwnd: HWND, bytes: &[u8]) {
    let px = STATE.with(|s| metrics(&s.borrow()).avatar);
    let Some(pic) = logo::circle_from_bytes(bytes, px) else { return };
    let set = START.with(|st| {
        let mut st = st.borrow_mut();
        let acct = st.as_mut().filter(|st| st.win == hwnd && !st.closing).and_then(|st| st.account.as_mut());
        acct.map(|a| a.pic = Some(pic)).is_some()
    });
    if set {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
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
}
