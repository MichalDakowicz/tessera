//! The Start menu and its short-lived worker share a slot for its batches: the recent files
//! first, then the index in parts (shortcuts, folders, Store apps), then the account picture.

use std::sync::atomic::{AtomicBool, Ordering};

use super::start_home::Slot;
use super::start_recent::{self, Recent};
use super::start_search::{scan_apps, scan_files};
use super::start_user_pic;
use super::*;

pub(super) type Results = Arc<Mutex<Vec<Batch>>>;

#[derive(Default)]
pub(super) struct Batch {
    pub entries: Vec<Entry>,
    /// The recent files, in the first batch only.
    pub recent: Option<Vec<Recent>>,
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
        // A few dozen shortcuts, shown before the index walks are done.
        let recent = start_recent::read(&cancel);
        if !post(bar, &results, &cancel, Batch { recent: Some(recent), ..Batch::default() }) {
            return;
        }
        let Some(entries) = scan_apps(&cancel) else { return };
        let shortcuts = entries.iter().map(|entry| (entry.name.clone(), entry.path.clone())).collect();
        // The shortcuts fill the All list before a large folder walk is done.
        if !post(bar, &results, &cancel, Batch { entries, ..Batch::default() }) {
            return;
        }
        let Some(files) = scan_files(paths, &cancel) else { return };
        if !files.is_empty() && !post(bar, &results, &cancel, Batch { entries: files, ..Batch::default() }) {
            return;
        }
        let entries = start_apps::scan(shortcuts, cancelled);
        if !post(bar, &results, &cancel, Batch { entries, done: true, ..Batch::default() }) {
            return;
        }
        // The picture read could block on a remote path, so it comes last and never holds
        // back the index.
        if let Some(picture) = avatar.and_then(|px| start_user_pic::read(px, cancelled)) {
            post(bar, &results, &cancel, Batch { picture: Some(picture), ..Batch::default() });
        }
    });
}

/// Take the scan batches the worker posted: index entries, recent files, and the All list
/// rebuilt over the grown index. A home selection on an app follows it into the new list.
/// Returns whether the index or recent files changed, and the account picture bytes if the
/// worker posted them (decoded by the caller outside these borrows).
pub(super) unsafe fn take(hwnd: HWND) -> (bool, Option<Vec<u8>>) {
    let c = client_rect(hwnd);
    STATE.with(|s| {
        let s = s.borrow();
        let m = metrics(&s);
        let pins = s.start_tiles.len();
        START.with(|st| {
            let mut st = st.borrow_mut();
            let Some(st) = st.as_mut().filter(|st| st.win == hwnd && !st.closing) else { return (false, None) };
            let (mut index, mut picture) = (Vec::new(), None);
            for batch in drain(&st.scan) {
                match batch.picture {
                    Some(bytes) => picture = Some(bytes),
                    None => index.push(batch),
                }
            }
            if index.is_empty() {
                return (false, picture);
            }
            let before = start_home::of(st, pins, &c, &m);
            let app = st.sel.and_then(|i| match before.slot(i) {
                Some(Slot::Line(j)) => st.all.get(j).copied(),
                _ => None,
            });
            for batch in index {
                st.index.extend(batch.entries);
                if let Some(recent) = batch.recent {
                    st.recent = recent;
                    st.recent_ready = true;
                }
                st.scanning = !batch.done;
            }
            st.all = start_all::lines(&st.index);
            let after = start_home::of(st, pins, &c, &m);
            if let Some(app) = app {
                st.sel = st.all.iter().position(|&l| l == app).map(|j| after.index(Slot::Line(j)));
            } else if st.sel.is_some_and(|i| i >= after.len()) {
                st.sel = None;
            }
            st.hover = None;
            st.scroll = st.scroll.clamp(0, after.max_scroll());
            (true, picture)
        })
    })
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
        assert!(push(&results, &flag, Batch { done: true, ..Batch::default() }));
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
