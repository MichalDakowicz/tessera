//! Config loading and small helpers shared by the shell: paths, strings, icons.

use super::*;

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

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Resolve a bare name like `notepad.exe` only through plain files on fixed drives.
pub(crate) fn resolve(path: &str) -> PathBuf {
    let p = Path::new(path);
    if !path_probe::is_bare(path) {
        return p.to_path_buf();
    }
    let search = std::env::var_os("PATH");
    std::env::current_dir()
        .ok()
        .into_iter()
        .chain(search.iter().flat_map(std::env::split_paths))
        .map(|d| d.join(path))
        .find(|c| path_probe::is_plain_file(&c.to_string_lossy()))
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

/// The shell's stock icon `id` (a generic application, folder or file), owned by the caller;
/// null on failure.
///
/// # Safety
///
/// `id` must be a valid `SHSTOCKICONID`; the returned `HICON` (when valid) is owned by the caller
/// and must be freed with `DestroyIcon`.
pub(crate) unsafe fn stock_icon(id: SHSTOCKICONID) -> HICON {
    let mut info = SHSTOCKICONINFO { cbSize: std::mem::size_of::<SHSTOCKICONINFO>() as u32, ..Default::default() };
    // SAFETY: `info` is sized for the call; the returned HICON is owned like file_icon's.
    match SHGetStockIconInfo(id, SHGSI_ICON | SHGSI_LARGEICON, &mut info) {
        Ok(()) => info.hIcon,
        Err(_) => HICON::default(),
    }
}
