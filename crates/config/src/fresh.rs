//! Noticing that `config.json` changed outside settings, and tidying temp files.
//!
//! Frames only happen on input or focus, so checking here is event driven, not polling.

use std::path::Path;
use std::time::{Duration, SystemTime};

/// Cheap fingerprint of the file: length and modified time (None: no file).
pub type Stamp = Option<(u64, Option<SystemTime>)>;

pub fn stamp(path: &Path) -> Stamp {
    std::fs::metadata(path).ok().map(|m| (m.len(), m.modified().ok()))
}

/// True when the file's bytes differ from `disk` (None: missing). The bytes are only read
/// when the fingerprint moved from `*seen`, which is then updated.
pub fn changed_outside(path: &Path, seen: &mut Stamp, disk: Option<&[u8]>) -> bool {
    let now = stamp(path);
    if now == *seen {
        return false;
    }
    *seen = now;
    match std::fs::read(path) {
        Ok(b) => Some(b.as_slice()) != disk,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => disk.is_some(),
        Err(_) => {
            // Locked mid-write: look again at the next frame.
            *seen = Some((u64::MAX, None));
            false
        }
    }
}

/// Delete `<file name>.*.tmp` leftovers (from a killed save) in `path`'s folder that are at
/// least `min_age` old.
pub fn clean_stale_tmp(path: &Path, min_age: Duration) {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().map(|n| n.to_string_lossy().into_owned())) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let prefix = format!("{name}.");
    for e in entries.flatten() {
        let f = e.file_name().to_string_lossy().into_owned();
        if !(f.starts_with(&prefix) && f.ends_with(".tmp")) {
            continue;
        }
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if old.is_some_and(|a| a >= min_age) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("tessera-fresh-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn notices_outside_change_only_when_bytes_differ() {
        let d = dir("change");
        let p = d.join("config.json");
        std::fs::write(&p, "{}").unwrap();
        let mut seen = stamp(&p);
        assert!(!changed_outside(&p, &mut seen, Some(b"{}")));
        // Rewritten with the same bytes: fingerprint may move, bytes do not.
        std::fs::write(&p, "{}").unwrap();
        assert!(!changed_outside(&p, &mut seen, Some(b"{}")));
        std::fs::write(&p, "{ }").unwrap();
        assert!(changed_outside(&p, &mut seen, Some(b"{}")));
        // Reported once per change: the caller reloads, or the fingerprint is already current.
        assert!(!changed_outside(&p, &mut seen, Some(b"{}")));
        std::fs::remove_file(&p).unwrap();
        assert!(changed_outside(&p, &mut seen, Some(b"{ }")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn stale_temp_files_are_removed() {
        let d = dir("tmp");
        let p = d.join("config.json");
        std::fs::write(&p, "{}").unwrap();
        std::fs::write(d.join("config.json.123.tmp"), "x").unwrap();
        std::fs::write(d.join("other.json.123.tmp"), "x").unwrap();
        clean_stale_tmp(&p, Duration::from_secs(3600));
        assert!(d.join("config.json.123.tmp").exists(), "fresh files stay");
        clean_stale_tmp(&p, Duration::ZERO);
        assert!(!d.join("config.json.123.tmp").exists());
        assert!(d.join("other.json.123.tmp").exists() && p.exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
