//! One-shot metadata scan for a folder preview.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use windows::core::{Result, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::{
    FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM, FIND_FIRST_EX_ON_DISK_ENTRIES_ONLY, INVALID_FILE_ATTRIBUTES,
    WIN32_FIND_DATAW,
};
use windows::Win32::UI::Shell::StrCmpLogicalW;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use self::path::{checked, local_data};
use crate::cfg::{attrs_of, path_probe::is_direct_fixed, wide};

#[path = "folder_list/path.rs"]
mod path;

/// WPARAM holds the low 32 bits of the page token and LPARAM holds the high 32 bits.
pub(crate) const WM_FOLDER_LIST: u32 = WM_APP + 6;
const LIMIT: usize = 256;
const DOT: u16 = b'.' as u16;

pub(crate) struct Entry {
    pub name: OsString,
    pub is_folder: bool,
}

pub(crate) enum Outcome {
    Unavailable,
    Listed { folder: PathBuf, entries: Vec<Entry>, limited: bool },
}

/// The UI owns one scan per page. Drop it on close, page change or reload to cancel.
pub(crate) struct Scan {
    token: u64,
    cancel: Arc<AtomicBool>,
    /// Filled once by the worker before it posts its notice.
    result: Arc<Mutex<Option<Outcome>>>,
}

impl Scan {
    /// Call with the UI destination and a fresh page token. A spawn error means unavailable.
    pub(crate) fn spawn(window: HWND, token: u64, path: String) -> std::io::Result<Self> {
        Self::spawn_worker(window, token, path).map(|(scan, _worker)| scan)
    }

    fn spawn_worker(window: HWND, token: u64, path: String) -> std::io::Result<(Self, JoinHandle<()>)> {
        let window = window.0 as isize;
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let result = Arc::new(Mutex::new(None));
        let send = Arc::clone(&result);
        let worker = std::thread::Builder::new().spawn(move || {
            let cancelled = || worker_cancel.load(Ordering::Relaxed);
            let Some(outcome) = read(&path, &cancelled) else { return };
            if !cancelled() && send.lock().map(|mut slot| *slot = Some(outcome)).is_ok() && !cancelled() {
                // SAFETY: this is a pointer-free notice. The page owns its result and
                // ignores late notices with a stale token, including a race with close.
                let _ = unsafe {
                    PostMessageW(
                        Some(HWND(window as *mut _)),
                        WM_FOLDER_LIST,
                        WPARAM(token as u32 as usize),
                        LPARAM((token >> 32) as isize),
                    )
                };
            }
        })?;
        Ok((Self { token, cancel, result }, worker))
    }

    /// Take the result for a matching notice without waiting for the worker.
    pub(crate) fn take(&self, token: u64) -> Option<Outcome> {
        (self.token == token).then(|| self.result.lock().ok()?.take()).flatten()
    }
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn read(path: &str, cancelled: &impl Fn() -> bool) -> Option<Outcome> {
    let Some(folder) = checked(path, is_direct_fixed, component_attrs, cancelled) else {
        return (!cancelled()).then_some(Outcome::Unavailable);
    };
    if cancelled() {
        return None;
    }
    let (search, first) = match Search::open(&folder.join("*").to_string_lossy()) {
        Ok(found) => found,
        Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => {
            // Nothing matched: an empty folder (a drive root lists no `.` entry).
            let empty = Outcome::Listed { folder: folder.to_path_buf(), entries: Vec::new(), limited: false };
            return (!cancelled()).then_some(empty);
        }
        Err(_) => return (!cancelled()).then_some(Outcome::Unavailable),
    };
    let raw = std::iter::once(Ok(first)).chain(std::iter::from_fn(move || search.next().transpose()));
    collect(folder, raw, cancelled)
}

fn collect(
    folder: &Path,
    mut raw: impl Iterator<Item = Result<WIN32_FIND_DATAW>>,
    cancelled: &impl Fn() -> bool,
) -> Option<Outcome> {
    let mut entries = Vec::new();
    let mut count = 0;
    let mut limited = false;
    while !cancelled() {
        let Some(data) = raw.next() else { break };
        let Ok(data) = data else { return (!cancelled()).then_some(Outcome::Unavailable) };
        let Some(end) = data.cFileName.iter().position(|&c| c == 0) else {
            return (!cancelled()).then_some(Outcome::Unavailable);
        };
        let name = &data.cFileName[..end];
        if matches!(name, [DOT] | [DOT, DOT]) {
            continue;
        }
        // One lookahead distinguishes a directory with exactly LIMIT children from a truncated one.
        if count == LIMIT {
            limited = true;
            break;
        }
        count += 1;
        let attrs = data.dwFileAttributes;
        if local_data(attrs) && attrs & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM).0 == 0 {
            let is_file = attrs & FILE_ATTRIBUTE_DIRECTORY.0 == 0;
            entries.push((is_file, data.cFileName[..=name.len()].to_vec()));
        }
    }
    drop(raw);
    if cancelled() {
        return None;
    }
    entries.sort_unstable_by(|(a_file, a), (b_file, b)| {
        a_file.cmp(b_file).then_with(|| {
            // SAFETY: the name buffers include the terminating NUL from the directory entry.
            let natural = unsafe { StrCmpLogicalW(PCWSTR(a.as_ptr()), PCWSTR(b.as_ptr())) };
            natural.cmp(&0).then_with(|| a.cmp(b))
        })
    });
    let entries = entries
        .into_iter()
        .map(|(is_file, name)| Entry { name: OsString::from_wide(&name[..name.len() - 1]), is_folder: !is_file })
        .collect();
    (!cancelled()).then(|| Outcome::Listed { folder: folder.to_path_buf(), entries, limited })
}

fn component_attrs(path: &str) -> u32 {
    if path.len() == 3 {
        // A direct drive root has no parent directory entry to query.
        return attrs_of(path);
    }
    // Read the parent's directory record, which includes flags like RECALL_ON_OPEN.
    Search::open(path).map_or(INVALID_FILE_ATTRIBUTES, |(_, data)| data.dwFileAttributes)
}

struct Search(HANDLE);

impl Search {
    fn open(pattern: &str) -> Result<(Self, WIN32_FIND_DATAW)> {
        let pattern = wide(pattern);
        let mut data = WIN32_FIND_DATAW::default();
        // SAFETY: pattern is NUL-terminated and the basic level writes a WIN32_FIND_DATAW.
        let handle = unsafe {
            FindFirstFileExW(
                PCWSTR(pattern.as_ptr()),
                FindExInfoBasic,
                std::ptr::from_mut(&mut data).cast(),
                FindExSearchNameMatch,
                None,
                FIND_FIRST_EX_ON_DISK_ENTRIES_ONLY,
            )
        }?;
        Ok((Self(handle), data))
    }

    fn next(&self) -> Result<Option<WIN32_FIND_DATAW>> {
        let mut data = WIN32_FIND_DATAW::default();
        // SAFETY: the search is still owned by self and data is writable.
        match unsafe { FindNextFileW(self.0, &mut data) } {
            Ok(()) => Ok(Some(data)),
            Err(e) if e.code() == ERROR_NO_MORE_FILES.to_hresult() => Ok(None),
            Err(e) => Err(e),
        }
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        // SAFETY: only successful searches construct Self, which owns the handle.
        let _ = unsafe { FindClose(self.0) };
    }
}

#[cfg(test)]
#[path = "folder_list/tests.rs"]
mod tests;
