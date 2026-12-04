//! Config loading and small helpers shared by the shell: paths, strings, icons.

use super::*;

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

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Resolve a bare name like `notepad.exe` through PATH so its icon can load.
pub(crate) fn resolve(path: &str) -> PathBuf {
    let p = Path::new(path);
    if p.components().count() > 1 || p.exists() {
        return p.to_path_buf();
    }
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|v| std::env::split_paths(&v).collect::<Vec<_>>())
        .map(|d| d.join(path))
        .find(|c| c.exists())
        .unwrap_or_else(|| p.to_path_buf())
}

pub(crate) fn file_name_lower(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// # Safety
///
/// `wp` is NUL-terminated for `SHGetFileInfoW`; the returned `HICON` (when valid) is owned by the
/// caller and must be freed with `DestroyIcon`.
pub(crate) unsafe fn file_icon(p: &Path) -> HICON {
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

    #[test]
    fn failed_stock_icon_query_falls_back_to_an_owned_icon() {
        // SAFETY: The fallback is an owned copy, destroyed once here.
        unsafe {
            let icon = or_app_icon(Err(E_FAIL.into()));
            assert!(!icon.is_invalid());
            assert!(DestroyIcon(icon).is_ok());
        }
    }
}
