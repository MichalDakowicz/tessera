//! Wakes the UI when something in the config folder changes, so an idle window still shows
//! outside edits. One thread, blocked in the kernel until a change or until [`Watcher`] drops.

use std::path::Path;
use std::thread::JoinHandle;

use eframe::egui;
use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, INFINITE};

/// Raw handle that may cross to the watcher thread: kernel handles are usable from any thread.
#[derive(Clone, Copy)]
struct Raw(HANDLE);
unsafe impl Send for Raw {}

pub struct Watcher {
    stop: HANDLE,
    thread: Option<JoinHandle<()>>,
}

impl Watcher {
    /// Watch `dir` (created if missing). None when the folder cannot be watched; the window
    /// then just refreshes on input as before.
    pub fn start(dir: &Path, ctx: egui::Context) -> Option<Self> {
        let _ = std::fs::create_dir_all(dir);
        // SAFETY: plain Win32 calls with owned, valid arguments; handles are closed on every path.
        let (change, stop) = unsafe {
            let change = FindFirstChangeNotificationW(
                &HSTRING::from(dir.as_os_str()),
                false,
                FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE,
            )
            .ok()?;
            let Ok(stop) = CreateEventW(None, true, false, None) else {
                let _ = FindCloseChangeNotification(change);
                return None;
            };
            (change, stop)
        };
        {
            let (c, s) = (Raw(change), Raw(stop));
            let thread = std::thread::spawn(move || {
                let (c, s) = (c, s);
                loop {
                    // SAFETY: both handles stay open until this thread closes `c` below and
                    // `Watcher::drop` closes `s` after joining.
                    let r = unsafe { WaitForMultipleObjects(&[c.0, s.0], false, INFINITE) };
                    if r != WAIT_OBJECT_0 || unsafe { FindNextChangeNotification(c.0) }.is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
                let _ = unsafe { FindCloseChangeNotification(c.0) };
            });
            Some(Self { stop, thread: Some(thread) })
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // SAFETY: `stop` is a valid event owned by this struct; closed once, after the join.
        unsafe {
            let _ = SetEvent(self.stop);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
            let _ = CloseHandle(self.stop);
        }
    }
}
