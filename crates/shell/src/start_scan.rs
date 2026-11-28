//! The Start menu and its short-lived worker share a slot for the two index batches and the
//! account picture.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use super::start_apps;
use super::start_search::{scan_apps, scan_files, Entry};
use super::start_user_pic;
use super::WM_START_FILES;

pub(super) type Results = Arc<Mutex<Vec<Batch>>>;

#[derive(Default)]
pub(super) struct Batch {
    pub entries: Vec<Entry>,
    pub done: bool,
    /// The account picture file's bytes, in a batch of its own, decoded on the UI thread.
    pub picture: Option<Vec<u8>>,
}

/// Scan for the menu: first the apps and `paths`, then the Store apps, then the account picture
/// for an `avatar` px wide avatar (`None` when the account is hidden).
pub(super) fn spawn(bar: HWND, paths: Vec<String>, avatar: Option<i32>, results: Results, cancel: Arc<AtomicBool>) {
    let bar = bar.0 as isize;
    std::thread::spawn(move || {
        let cancelled = || cancel.load(Ordering::Relaxed);
        let Some(mut entries) = scan_apps(&cancel) else { return };
        let shortcuts = entries.iter().map(|entry| (entry.name.clone(), entry.path.clone())).collect();
        let Some(files) = scan_files(paths, &cancel) else { return };
        entries.extend(files);
        post(bar, &results, &cancel, Batch { entries, ..Batch::default() });
        if cancelled() {
            return;
        }
        let entries = start_apps::scan(shortcuts, cancelled);
        post(bar, &results, &cancel, Batch { entries, done: true, picture: None });
        // The picture read could block on a remote path, so it comes last and never holds
        // back the index.
        if cancelled() {
            return;
        }
        if let Some(picture) = avatar.and_then(|px| start_user_pic::read(px, cancelled)) {
            post(bar, &results, &cancel, Batch { picture: Some(picture), ..Batch::default() });
        }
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

/// Take every batch posted so far, for the menu's `WM_START_FILES`.
pub(super) fn drain(results: &Results) -> Vec<Batch> {
    results.lock().map(|mut pending| std::mem::take(&mut *pending)).unwrap_or_default()
}

/// Queue `batch` unless the menu cancelled the scan; true when it was queued.
fn push(results: &Results, cancel: &AtomicBool, batch: Batch) -> bool {
    let Ok(mut pending) = results.lock() else { return false };
    if cancel.load(Ordering::Relaxed) {
        return false;
    }
    pending.push(batch);
    true
}

fn post(bar: isize, results: &Results, cancel: &AtomicBool, batch: Batch) -> bool {
    // SAFETY: posting cannot reenter this thread. The resident bar forwards a pointer-free
    // notice, and the current menu reads only its own queue.
    push(results, cancel, batch)
        && unsafe { PostMessageW(Some(HWND(bar as *mut c_void)), WM_START_FILES, WPARAM(0), LPARAM(0)).is_ok() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot() -> (Results, AtomicBool) {
        (Arc::new(Mutex::new(Vec::new())), AtomicBool::new(false))
    }

    #[test]
    fn a_picture_reaches_the_menu_in_its_own_batch() {
        let (results, flag) = slot();
        assert!(push(&results, &flag, Batch { picture: Some(vec![1, 2, 3]), ..Batch::default() }));
        let got = drain(&results);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].picture.as_deref(), Some(&[1u8, 2, 3][..]));
        assert!(got[0].entries.is_empty() && !got[0].done);
        assert!(drain(&results).is_empty());
    }

    #[test]
    fn a_picture_after_the_last_index_batch_still_arrives() {
        let (results, flag) = slot();
        assert!(push(&results, &flag, Batch { entries: Vec::new(), done: true, picture: None }));
        assert!(push(&results, &flag, Batch { picture: Some(vec![4]), ..Batch::default() }));
        let got = drain(&results);
        assert_eq!(got.len(), 2);
        assert!(got[0].done && got[0].picture.is_none());
        assert_eq!(got[1].picture.as_deref(), Some(&[4u8][..]));
    }

    #[test]
    fn a_cancelled_scan_drops_its_picture_and_takes_no_more() {
        let (results, flag) = slot();
        assert!(push(&results, &flag, Batch { picture: Some(vec![9]), ..Batch::default() }));
        cancel(&results, &flag);
        assert!(drain(&results).is_empty());
        assert!(!push(&results, &flag, Batch { picture: Some(vec![9]), ..Batch::default() }));
        assert!(drain(&results).is_empty());
    }
}
