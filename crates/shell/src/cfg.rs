//! Config loading and small helpers shared by the shell: paths, strings, icons.

use super::*;
use windows::Win32::Storage::FileSystem::{
    FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, GetFileAttributesW,
    FILE_ATTRIBUTE_REPARSE_POINT, FIND_FIRST_EX_FLAGS, WIN32_FIND_DATAW,
};

#[path = "path_probe.rs"]
pub(super) mod path_probe;

pub(crate) fn config_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("tessera")
}

pub(crate) fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

/// The config on disk. A missing file gives the defaults; a readable one its values; a file
/// that is unreadable (locked, odd encoding, syntax error) gives None so the caller keeps the
/// current config. Nothing is written here.
pub(crate) fn load_config() -> Option<Config> {
    match tessera_core::load_file(&config_path()) {
        tessera_core::Loaded::Missing => Some(Config::default()),
        tessera_core::Loaded::Parsed { cfg, .. } => Some(cfg),
        tessera_core::Loaded::Unreadable { .. } => None,
    }
}

pub(crate) struct StartupLocked;

/// Startup uses defaults for malformed or missing config. Preserve the OS error
/// from the read so only a sharing or lock violation requests another attempt.
pub(crate) fn startup_config() -> std::result::Result<Config, StartupLocked> {
    match std::fs::read(config_path()) {
        Ok(bytes) => {
            Ok(tessera_core::decode_config_bytes(&bytes).map(|text| Config::load_lenient(&text)).unwrap_or_default())
        }
        Err(e) if is_lock_error(&e) => Err(StartupLocked),
        Err(_) => Ok(Config::default()),
    }
}

fn is_lock_error(err: &std::io::Error) -> bool {
    matches!(
        err.raw_os_error().map(|code| WIN32_ERROR(code as u32)),
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION)
    )
}

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Read a component's own attributes. Callers check each parent first.
pub(crate) fn attrs_of(path: &str) -> u32 {
    let w = wide(path);
    // SAFETY: the terminated buffer outlives the call.
    unsafe { GetFileAttributesW(PCWSTR(w.as_ptr())) }
}

/// Read a reparse tag from the parent directory's entry without opening the component itself.
pub(crate) fn tag_of(path: &str) -> Option<u32> {
    let w = wide(path);
    let mut data = WIN32_FIND_DATAW::default();
    // SAFETY: w is terminated and the basic info level writes a WIN32_FIND_DATAW.
    // The caller has rejected wildcards. Close the search handle after reading this entry.
    unsafe {
        let handle = FindFirstFileExW(
            PCWSTR(w.as_ptr()),
            FindExInfoBasic,
            std::ptr::from_mut(&mut data).cast(),
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_FLAGS(0),
        )
        .ok()?;
        let _ = FindClose(handle);
    }
    (data.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0).then_some(data.dwReserved0)
}

/// Resolve a bare name like `notepad.exe` through local files and app execution aliases.
pub(crate) fn resolve(path: &str) -> PathBuf {
    resolve_with(path, || (std::env::current_dir().ok(), std::env::var_os("PATH")), path_probe::is_plain_file)
}

fn resolve_with(
    path: &str,
    search: impl FnOnce() -> (Option<PathBuf>, Option<std::ffi::OsString>),
    is_plain_file: impl Fn(&Path) -> bool,
) -> PathBuf {
    let p = Path::new(path);
    if !path_probe::is_bare(path) {
        return p.to_path_buf();
    }
    let (cwd, search) = search();
    cwd.into_iter()
        .chain(search.iter().flat_map(std::env::split_paths))
        .map(|d| d.join(path))
        .find(|c| is_plain_file(c))
        .unwrap_or_else(|| p.to_path_buf())
}

pub(crate) fn file_name_lower(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// # Safety
///
/// COM must be initialized. The returned `HICON` (when valid) is owned by the caller and must
/// be freed with `DestroyIcon`.
pub(crate) unsafe fn file_icon(p: &Path) -> HICON {
    if !path_probe::is_fixed(p) {
        return HICON::default();
    }
    let wp = wide(&p.to_string_lossy());
    let mut info = SHFILEINFOW::default();
    SHGetFileInfoW(
        PCWSTR(wp.as_ptr()),
        FILE_FLAGS_AND_ATTRIBUTES(0),
        Some(&mut info),
        std::mem::size_of::<SHFILEINFOW>() as u32,
        SHGFI_ICON | SHGFI_LARGEICON,
    );
    info.hIcon
}

/// The icon for a pin at `p`, or the shell's generic application (or folder) icon when the
/// target is missing, so the pin never draws as a bare label.
///
/// # Safety
///
/// The returned `HICON` (when valid) is owned by the caller and must be freed with `DestroyIcon`.
pub(crate) unsafe fn pin_icon(p: &Path, is_app: bool) -> HICON {
    let icon = file_icon(p);
    if !icon.is_invalid() {
        return icon;
    }
    stock_icon(if is_app { SIID_APPLICATION } else { SIID_FOLDER })
}

/// The shell's stock icon `id` (a generic application, folder or file), owned by the caller. When
/// the shell cannot give it, the system's generic application icon, so the slot is not blank; null
/// only if that copy fails too.
///
/// # Safety
///
/// `id` must be a valid `SHSTOCKICONID`; the returned `HICON` (when valid) is owned by the caller
/// and must be freed with `DestroyIcon`.
pub(crate) unsafe fn stock_icon(id: SHSTOCKICONID) -> HICON {
    or_app_icon(query_stock_icon(id))
}

/// The stock icon query itself, keeping its error code.
///
/// # Safety
///
/// As `stock_icon`.
pub(crate) unsafe fn query_stock_icon(id: SHSTOCKICONID) -> Result<HICON> {
    let mut info = SHSTOCKICONINFO { cbSize: std::mem::size_of::<SHSTOCKICONINFO>() as u32, ..Default::default() };
    // SAFETY: `info` is sized for the call; the returned HICON is owned like file_icon's.
    SHGetStockIconInfo(id, SHGSI_ICON | SHGSI_LARGEICON, &mut info).map(|()| info.hIcon)
}

/// The queried icon, or an owned copy of the system application icon when the query failed.
///
/// # Safety
///
/// A valid `HICON` in `query` is owned by the caller, as is the returned one.
unsafe fn or_app_icon(query: Result<HICON>) -> HICON {
    match query {
        Ok(icon) if !icon.is_invalid() => icon,
        // SAFETY: The system icon is shared; the copy is what the caller may destroy.
        _ => LoadIconW(None, IDI_APPLICATION).and_then(|i| CopyIcon(i)).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Error, ErrorKind};

    #[test]
    fn failed_stock_icon_query_falls_back_to_an_owned_icon() {
        // SAFETY: The fallback is an owned copy, destroyed once here.
        unsafe {
            let icon = or_app_icon(Err(E_FAIL.into()));
            assert!(!icon.is_invalid());
            assert!(DestroyIcon(icon).is_ok());
        }
    }

    #[test]
    fn only_windows_sharing_and_lock_violations_need_a_retry() {
        for code in [ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION] {
            assert!(is_lock_error(&Error::from_raw_os_error(code.0 as i32)));
        }
        for code in [ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND] {
            assert!(!is_lock_error(&Error::from_raw_os_error(code.0 as i32)));
        }
        assert!(!is_lock_error(&Error::from(ErrorKind::WouldBlock)));
    }
}
