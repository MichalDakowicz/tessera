//! "Start tessera with Windows": one REG_SZ value under HKCU `...\Run`.

use std::path::{Path, PathBuf};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::*;

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const VALUE: PCWSTR = w!("tessera");

/// The `tessera.exe` sitting next to the running config app, if it exists.
pub fn shell_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.parent()?.join("tessera.exe");
    exe.is_file().then_some(exe)
}

/// The command stored in the Run value: the full path in double quotes.
pub fn command_for(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

/// An open Run key. Invariant: `0` is a valid key handle until `Drop`.
struct RunKey(HKEY);

impl RunKey {
    fn open() -> Result<Self, String> {
        let mut key = HKEY::default();
        // SAFETY: `key` is a valid out pointer; the subkey is a static wide string.
        let err = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, KEY_QUERY_VALUE | KEY_SET_VALUE, &mut key) };
        err.ok().map_err(|e| e.message())?;
        Ok(Self(key))
    }
}

impl Drop for RunKey {
    fn drop(&mut self) {
        // SAFETY: the handle is valid per the struct invariant and closed once.
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

/// What the Run value says about this copy of tessera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Startup {
    /// No value.
    Off,
    /// The value launches this copy.
    On,
    /// A value exists but launches something else.
    Elsewhere,
}

/// Pure comparison: `value` is the stored command, `exe` this copy's shell.
pub fn classify(value: Option<&str>, exe: Option<&Path>) -> Startup {
    match (value, exe) {
        (None, _) => Startup::Off,
        (Some(v), Some(e)) if same_command(v, e) => Startup::On,
        _ => Startup::Elsewhere,
    }
}

/// The stored command launches `exe`: ignoring surrounding whitespace, optional quotes and
/// letter case in the path.
fn same_command(value: &str, exe: &Path) -> bool {
    let norm = |s: &str| {
        let s = s.trim();
        s.strip_prefix('"').and_then(|r| r.strip_suffix('"')).unwrap_or(s).trim().to_lowercase()
    };
    norm(value) == norm(&exe.to_string_lossy())
}

/// Current state of the `tessera` Run value relative to `exe`.
pub fn status(exe: Option<&Path>) -> Startup {
    classify(read_value().as_deref(), exe)
}

/// The `tessera` Run value as a string, or None when missing or not REG_SZ.
fn read_value() -> Option<String> {
    let mut bytes = 0u32;
    // SAFETY: static subkey and value names; only the size out pointer is given, which probes the length.
    let probe = unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE, RRF_RT_REG_SZ, None, None, Some(&mut bytes)) };
    if probe.is_err() || bytes == 0 {
        return None;
    }
    let mut buf = vec![0u16; bytes as usize / 2 + 1];
    let mut cap = (buf.len() * 2) as u32;
    // SAFETY: `buf` is valid for `cap` bytes and outlives the call; `cap` is updated to the bytes written.
    let got = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            VALUE,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut cap),
        )
    };
    if got.is_err() {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

/// Write the Run value (`on`) or delete it (`!on`; a missing value is fine).
pub fn set_enabled(on: bool, exe: &Path) -> Result<(), String> {
    let key = RunKey::open()?;
    if on {
        let wide: Vec<u16> = command_for(exe).encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: the byte view covers exactly the u16 buffer, which outlives the call.
        let bytes = unsafe { std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2) };
        // SAFETY: valid handle and static value name.
        unsafe { RegSetValueExW(key.0, VALUE, None, REG_SZ, Some(bytes)) }.ok().map_err(|e| e.message())
    } else {
        // SAFETY: valid handle and static value name.
        let err = unsafe { RegDeleteValueW(key.0, VALUE) };
        if err == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        err.ok().map_err(|e| e.message())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_is_quoted() {
        assert_eq!(command_for(Path::new(r"C:\a\tessera.exe")), r#""C:\a\tessera.exe""#);
    }

    #[test]
    fn classify_compares_command_case_insensitively() {
        let exe = Path::new(r"C:\Apps\tessera.exe");
        assert_eq!(classify(None, Some(exe)), Startup::Off);
        assert_eq!(classify(Some(r#""C:\Apps\tessera.exe""#), Some(exe)), Startup::On);
        assert_eq!(classify(Some(r#""c:\apps\TESSERA.EXE""#), Some(exe)), Startup::On);
        assert_eq!(classify(Some(r#""C:\Other\tessera.exe""#), Some(exe)), Startup::Elsewhere);
        assert_eq!(classify(Some(r"C:\Apps\tessera.exe"), Some(exe)), Startup::On);
        assert_eq!(classify(Some(r#"  "C:\Apps\tessera.exe"  "#), Some(exe)), Startup::On);
        assert_eq!(classify(Some(r"C:\Apps\Tessera.EXE "), Some(exe)), Startup::On);
        assert_eq!(classify(Some(r#""C:\Apps\tessera.exe" --x"#), Some(exe)), Startup::Elsewhere);
        let u = Path::new("C:\\Apps\\\u{c9}t\u{e9}\\tessera.exe");
        assert_eq!(classify(Some("\"c:\\apps\\\u{e9}t\u{c9}\\TESSERA.exe\""), Some(u)), Startup::On);
        assert_eq!(classify(Some(r#""C:\Apps\tessera.exe""#), None), Startup::Elsewhere);
        assert_eq!(classify(None, None), Startup::Off);
    }

    #[test]
    fn command_keeps_spaces_in_one_quoted_token() {
        let p = Path::new(r"C:\Program Files\tessera app\tessera.exe");
        assert_eq!(command_for(p), r#""C:\Program Files\tessera app\tessera.exe""#);
    }

    #[test]
    #[ignore = "changes the current user's Windows startup registry value"]
    fn live_toggle_round_trip() {
        struct Restore {
            key: RunKey,
            original: Option<(REG_VALUE_TYPE, Vec<u8>)>,
        }
        impl Drop for Restore {
            fn drop(&mut self) {
                unsafe {
                    match &self.original {
                        Some((kind, bytes)) => {
                            RegSetValueExW(self.key.0, VALUE, None, *kind, Some(bytes)).ok().expect("restore Run value")
                        }
                        None => {
                            let result = RegDeleteValueW(self.key.0, VALUE);
                            if result != ERROR_FILE_NOT_FOUND {
                                result.ok().expect("remove test Run value");
                            }
                        }
                    }
                }
            }
        }

        let key = RunKey::open().expect("open Run key");
        let mut kind = REG_VALUE_TYPE::default();
        let mut size = 0;
        let result = unsafe { RegQueryValueExW(key.0, VALUE, None, Some(&mut kind), None, Some(&mut size)) };
        let original = if result == ERROR_FILE_NOT_FOUND {
            None
        } else {
            result.ok().expect("query Run value size");
            let mut bytes = vec![0; size as usize];
            unsafe { RegQueryValueExW(key.0, VALUE, None, Some(&mut kind), Some(bytes.as_mut_ptr()), Some(&mut size)) }
                .ok()
                .expect("read original Run value");
            bytes.truncate(size as usize);
            Some((kind, bytes))
        };
        let _restore = Restore { key, original };
        let exe = PathBuf::from(
            std::env::var_os("TESSERA_TEST_EXE").expect("set TESSERA_TEST_EXE to the full path of tessera.exe"),
        );
        assert!(exe.is_absolute() && exe.is_file());
        println!("before status: {:?}", status(Some(&exe)));
        set_enabled(true, &exe).expect("enable startup");
        assert_eq!(read_value().as_deref(), Some(command_for(&exe).as_str()));
        assert_eq!(status(Some(&exe)), Startup::On);
        println!("on: {:?}", read_value());
        set_enabled(false, &exe).expect("disable startup");
        assert_eq!(read_value(), None);
        assert_eq!(status(Some(&exe)), Startup::Off);
        println!("off: {:?}", read_value());
    }
}
