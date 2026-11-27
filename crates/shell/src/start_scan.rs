//! The Start menu and its short-lived worker share a slot for the two index batches.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use super::start_apps;
use super::start_search::{scan_apps, scan_files, Entry};
use super::WM_START_FILES;

pub(super) type Results = Arc<Mutex<Vec<Batch>>>;

pub(super) struct Batch {
    pub entries: Vec<Entry>,
    pub done: bool,
}

pub(super) fn spawn(bar: HWND, paths: Vec<String>, results: Results, cancel: Arc<AtomicBool>) {
    let bar = bar.0 as isize;
    std::thread::spawn(move || {
        let Some(mut entries) = scan_apps(&cancel) else { return };
        let shortcuts = entries.iter().map(|entry| (entry.name.clone(), entry.path.clone())).collect();
        let Some(files) = scan_files(paths, &cancel) else { return };
        entries.extend(files);
        post(bar, &results, &cancel, Batch { entries, done: false });
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let entries = start_apps::scan(shortcuts, || cancel.load(Ordering::Relaxed));
        post(bar, &results, &cancel, Batch { entries, done: true });
    });
}

pub(super) fn cancel(results: &Results, cancel: &AtomicBool) {
    // Serialize cancellation with publication so the worker cannot post after cancellation.
    let pending = results.lock();
    cancel.store(true, Ordering::Relaxed);
    // A worker still running holds the slot until it ends; free unread batches now.
    if let Ok(mut pending) = pending {
        *pending = Vec::new();
    }
}

fn post(bar: isize, results: &Results, cancel: &AtomicBool, batch: Batch) -> bool {
    let Ok(mut pending) = results.lock() else { return false };
    if cancel.load(Ordering::Relaxed) {
        return false;
    }
    pending.push(batch);
    // SAFETY: posting cannot reenter this thread. The resident bar forwards a pointer-free
    // notice, and the current menu reads only its own queue.
    unsafe { PostMessageW(Some(HWND(bar as *mut c_void)), WM_START_FILES, WPARAM(0), LPARAM(0)).is_ok() }
}
