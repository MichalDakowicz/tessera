//! The one rule for reading and overwriting `config.json`, used by both apps.
//!
//! "Clean" means nothing was lost in reading: no value dropped or reset, no value changed
//! by `sanitized`, and no key the schema does not know (a misspelled key would otherwise be
//! silently deleted by the next save). A file with any of those is backed up before a write.
//!
//! A writer may replace the file only when it is missing, or when it parsed as a JSON
//! object and is clean UTF-8 (or when its bytes were first copied to a backup, or the
//! user explicitly chose to start from defaults after such a copy). Anything the reader
//! could not make sense of is never overwritten.

use std::fs::OpenOptions;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::{decode_config_bytes, is_utf16_config, Config};

/// What reading the config file gave.
// Made once per read and matched straight away, so the inline `Config` costs nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum Loaded {
    /// No such file.
    Missing,
    /// Decoded and a JSON object. `clean` is false when values were dropped, reset or
    /// clamped, or keys were not recognised;
    /// `utf16` when the file is UTF-16 text; `bytes` is the file as it was on disk.
    Parsed { cfg: Config, clean: bool, utf16: bool, bytes: Vec<u8> },
    /// Could not be read (`bytes` None: locked, access denied) or is not a JSON object
    /// in a readable encoding (trailing comma, truncated, empty, garbage, `[]`).
    Unreadable { bytes: Option<Vec<u8>>, reason: String },
}

/// Read and classify `path`. See [`Loaded`].
pub fn load_file(path: &Path) -> Loaded {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => return Loaded::Missing,
        Err(e) => return Loaded::Unreadable { bytes: None, reason: e.to_string() },
    };
    let Some(text) = decode_config_bytes(&bytes) else {
        return Loaded::Unreadable { bytes: Some(bytes), reason: "not readable text".into() };
    };
    if !matches!(serde_json::from_str::<serde_json::Value>(&text), Ok(serde_json::Value::Object(_))) {
        return Loaded::Unreadable { bytes: Some(bytes), reason: "not a JSON object".into() };
    }
    let (cfg, clean) = Config::load_checked(&text);
    let utf16 = is_utf16_config(&bytes);
    Loaded::Parsed { cfg, clean, utf16, bytes }
}

/// Save `bytes` next to `path` as `<name>.bad`, or `<name>.bad.1`, `.bad.2`, ... when that
/// one holds something different. Never overwrites a different backup; an identical one
/// is reused. Returns the backup's path.
pub fn backup(path: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    for n in 0..1000 {
        let suffix = if n == 0 { ".bad".to_string() } else { format!(".bad.{n}") };
        let cand = path.with_file_name(format!("{name}{suffix}"));
        match std::fs::read(&cand) {
            Ok(b) if b == bytes => return Ok(cand),
            Ok(_) => continue,
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            // A directory or locked file in the way: try the next name.
            Err(_) => continue,
        }
        match OpenOptions::new().write(true).create_new(true).open(&cand) {
            Ok(mut f) => {
                // A partial copy must not be left behind: it would pass for a real backup.
                if let Err(e) = f.write_all(bytes).and_then(|_| f.sync_all()) {
                    drop(f);
                    let _ = std::fs::remove_file(&cand);
                    return Err(e);
                }
                return Ok(cand);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("no free backup name"))
}

/// Write `cfg` to `path` through a temp file and a rename, so a reader never sees half a
/// file. Callers must have passed the rule above first.
pub fn write_atomic(path: &Path, cfg: &Config) -> io::Result<()> {
    write_atomic_if(path, cfg, &Expect::Anything).map(|_| ())
}

/// What the file must hold at the moment it is replaced.
pub enum Expect<'a> {
    Anything,
    /// Exactly these bytes (None: no file).
    Bytes(Option<&'a [u8]>),
}

/// Like [`write_atomic`], but the temp file is written and synced first, then `path` is read
/// again, and only if it still matches `expect` is it replaced. Ok(false): it changed
/// meanwhile, nothing was replaced and the temp file is gone; the caller decides again.
pub fn write_atomic_if(path: &Path, cfg: &Config, expect: &Expect) -> io::Result<bool> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = cfg.to_json().map_err(io::Error::other)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // The pid keeps two processes (shell and settings) from sharing one temp file.
    let tmp = path.with_file_name(format!("{name}.{}.tmp", std::process::id()));
    let result = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(json.as_bytes())?;
        f.sync_all()?;
        drop(f);
        if let Expect::Bytes(want) = expect {
            let now = match std::fs::read(path) {
                Ok(b) => Some(b),
                Err(e) if e.kind() == ErrorKind::NotFound => None,
                Err(e) => return Err(e),
            };
            if now.as_deref() != *want {
                return Ok(false);
            }
        }
        std::fs::rename(&tmp, path).map(|_| true)
    })();
    if !matches!(result, Ok(true)) {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// The config to apply an edit to, following the rule: the file's own contents when it is
/// missing (defaults) or clean; when it needs cleaning, only after its bytes were backed
/// up. None means the file must not be written (unreadable, or the backup failed).
pub fn load_for_edit(path: &Path) -> Option<Config> {
    load_for_edit_bytes(path).map(|(cfg, _)| cfg)
}

/// [`load_for_edit`] plus the bytes the config came from (None: no file), to hand to
/// [`write_atomic_if`] so a change made in between is noticed.
pub fn load_for_edit_bytes(path: &Path) -> Option<(Config, Option<Vec<u8>>)> {
    match load_file(path) {
        Loaded::Missing => Some((Config::default(), None)),
        Loaded::Parsed { cfg, clean, utf16, bytes } => {
            (clean && !utf16 || backup(path, &bytes).is_ok()).then_some((cfg, Some(bytes)))
        }
        Loaded::Unreadable { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("tessera-file-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn classify(bytes: &[u8]) -> Loaded {
        let d = dir("classify");
        let p = d.join("config.json");
        std::fs::write(&p, bytes).unwrap();
        let l = load_file(&p);
        let _ = std::fs::remove_dir_all(&d);
        l
    }

    #[test]
    fn missing_and_clean() {
        let d = dir("missing");
        assert_eq!(load_file(&d.join("config.json")), Loaded::Missing);
        let _ = std::fs::remove_dir_all(&d);
        assert!(matches!(classify(b"{}"), Loaded::Parsed { clean: true, utf16: false, .. }));
        assert!(matches!(classify(b"\xEF\xBB\xBF{}"), Loaded::Parsed { clean: true, utf16: false, .. }));
    }

    #[test]
    fn unclean_and_utf16() {
        assert!(matches!(classify(br#"{"taskbar":{"position":"middle"}}"#), Loaded::Parsed { clean: false, .. }));
        let mut u = vec![0xFF, 0xFE];
        u.extend("{}".encode_utf16().flat_map(|c| c.to_le_bytes()));
        assert!(matches!(classify(&u), Loaded::Parsed { clean: true, utf16: true, .. }));
    }

    #[test]
    fn broken_files_are_unreadable_with_bytes() {
        let cases: [&[u8]; 6] = [b"{\"a\":1,}", b"{\"a\":", b"", b"garbage", b"[]", b"{\"p\":\"caf\xE9\"}"];
        for b in cases {
            match classify(b) {
                Loaded::Unreadable { bytes, .. } => assert_eq!(bytes.as_deref(), Some(b)),
                other => panic!("{b:?} gave {other:?}"),
            }
        }
    }

    #[test]
    fn read_error_has_no_bytes() {
        let d = dir("readerr");
        // A directory where the file should be cannot be read.
        std::fs::create_dir(d.join("config.json")).unwrap();
        assert!(matches!(load_file(&d.join("config.json")), Loaded::Unreadable { bytes: None, .. }));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn backup_never_overwrites_a_different_copy() {
        let d = dir("backup");
        let p = d.join("config.json");
        let a = backup(&p, b"one").unwrap();
        assert_eq!(a, d.join("config.json.bad"));
        assert_eq!(backup(&p, b"one").unwrap(), a, "identical copy is reused");
        let b = backup(&p, b"two").unwrap();
        assert_eq!(b, d.join("config.json.bad.1"));
        let c = backup(&p, b"three").unwrap();
        assert_eq!(c, d.join("config.json.bad.2"));
        assert_eq!(backup(&p, b"two").unwrap(), b);
        assert_eq!(std::fs::read(&a).unwrap(), b"one");
        assert_eq!(std::fs::read(&b).unwrap(), b"two");
        assert_eq!(std::fs::read(&c).unwrap(), b"three");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn backup_fails_without_folder() {
        let d = dir("nofolder");
        assert!(backup(&d.join("missing").join("config.json"), b"x").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn edit_rule() {
        let d = dir("edit");
        let p = d.join("config.json");
        assert_eq!(load_for_edit(&p), Some(Config::default()));
        std::fs::write(&p, "{ not json").unwrap();
        assert_eq!(load_for_edit(&p), None);
        assert!(!d.join("config.json.bad").exists(), "unreadable is neither backed up nor written");
        std::fs::write(&p, r#"{"taskbar":{"position":"middle"}}"#).unwrap();
        assert!(load_for_edit(&p).is_some());
        assert!(d.join("config.json.bad").exists());
        std::fs::write(&p, "{}").unwrap();
        let before = std::fs::read_dir(&d).unwrap().count();
        assert!(load_for_edit(&p).is_some());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), before, "clean file needs no backup");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn edit_skipped_when_backup_fails() {
        let d = dir("editfail");
        let p = d.join("config.json");
        std::fs::write(&p, r#"{"taskbar":{"position":"middle"}}"#).unwrap();
        // Fill every backup name with a directory so no copy can be made.
        std::fs::create_dir(d.join("config.json.bad")).unwrap();
        for n in 1..1000 {
            std::fs::create_dir(d.join(format!("config.json.bad.{n}"))).unwrap();
        }
        assert_eq!(load_for_edit(&p), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn write_atomic_roundtrip() {
        let d = dir("write");
        let p = d.join("sub").join("config.json");
        write_atomic(&p, &Config::default()).unwrap();
        assert!(matches!(load_file(&p), Loaded::Parsed { clean: true, utf16: false, .. }));
        let left: Vec<_> = std::fs::read_dir(d.join("sub")).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left.len(), 1, "no temp file left: {left:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn write_if_notices_a_change() {
        let d = dir("writeif");
        let p = d.join("config.json");
        std::fs::write(&p, "{}").unwrap();
        let cfg = Config::default();
        assert!(!write_atomic_if(&p, &cfg, &Expect::Bytes(Some(b"{ }"))).unwrap());
        assert_eq!(std::fs::read(&p).unwrap(), b"{}");
        assert!(!write_atomic_if(&p, &cfg, &Expect::Bytes(None)).unwrap());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "temp removed");
        assert!(write_atomic_if(&p, &cfg, &Expect::Bytes(Some(b"{}"))).unwrap());
        assert!(matches!(load_file(&p), Loaded::Parsed { clean: true, .. }));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn failed_write_leaves_no_temp() {
        let d = dir("writefail");
        let p = d.join("config.json");
        // A directory in the way makes the rename fail after the temp was written.
        std::fs::create_dir(&p).unwrap();
        std::fs::write(p.join("x"), "x").unwrap();
        assert!(write_atomic(&p, &Config::default()).is_err());
        let names: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names.len(), 1, "{names:?}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
