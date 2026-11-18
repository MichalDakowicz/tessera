//! Config loading and small helpers shared by the shell: paths, strings, icons.

use super::*;

pub(crate) fn config_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("tessera")
}

/// The config on disk. A missing file gives the defaults; a file that exists but cannot be
/// read or decoded (locked, odd encoding) gives None so the caller keeps the current config.
pub(crate) fn load_config() -> Option<Config> {
    match std::fs::read(config_dir().join("config.json")) {
        Ok(bytes) => tessera_core::decode_config_bytes(&bytes).map(|t| Config::load_lenient(&t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Config::default()),
        Err(_) => None,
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
