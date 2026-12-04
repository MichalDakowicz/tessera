use super::*;
use crate::watch_retry::{sync_timer, Schedule, Source};
use windows::Win32::Foundation::{HWND, WAIT_ABANDONED_0, WAIT_FAILED, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::FILE_NOTIFY_CHANGE_DIR_NAME;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::WindowsAndMessaging::{MsgWaitForMultipleObjectsEx, MWMO_INPUTAVAILABLE, QS_ALLINPUT};

const FILE_CHANGES: FILE_NOTIFY_CHANGE =
    FILE_NOTIFY_CHANGE(FILE_NOTIFY_CHANGE_LAST_WRITE.0 | FILE_NOTIFY_CHANGE_FILE_NAME.0);

struct Notification(HANDLE);

impl Notification {
    fn open(path: &Path, changes: FILE_NOTIFY_CHANGE) -> Option<Self> {
        use std::os::windows::ffi::OsStrExt;
        let path: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        // SAFETY: path is a NUL-terminated buffer. The returned handle is owned by Self.
        unsafe { FindFirstChangeNotificationW(PCWSTR(path.as_ptr()), false, changes).ok().map(Self) }
    }

    fn rearm(&self) -> bool {
        // SAFETY: Self owns a live change notification handle.
        unsafe { FindNextChangeNotification(self.0).is_ok() }
    }
}

impl Drop for Notification {
    fn drop(&mut self) {
        // SAFETY: Self owns this change notification handle and closes it once.
        unsafe {
            let _ = FindCloseChangeNotification(self.0);
        }
    }
}

enum Watch {
    Folder { parent: Notification, files: Notification },
    Taskband(Registry),
}

impl Watch {
    fn open(source: Source) -> Option<Self> {
        let Some(dir) = folder_path(source) else { return Registry::open().map(Self::Taskband) };
        let parent = dir.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        // The files watch sees changes inside the folder. Watch its parent for
        // folder deletion and replacement, which the files watch cannot report.
        let parent = Notification::open(parent, FILE_NOTIFY_CHANGE_DIR_NAME)?;
        let files = Notification::open(&dir, FILE_CHANGES)?;
        Some(Self::Folder { parent, files })
    }

    fn handles(&self) -> [Option<HANDLE>; 2] {
        match self {
            Self::Folder { parent, files } => [Some(parent.0), Some(files.0)],
            Self::Taskband(registry) => [Some(registry.handle()), None],
        }
    }

    fn rearm(&mut self, source: Source, fired: HANDLE) -> bool {
        match self {
            Self::Folder { parent, files } if fired == parent.0 => {
                if !parent.rearm() {
                    return false;
                }
                // Open by path to follow a replacement even if it already exists.
                let Some(reopened) = folder_path(source).and_then(|dir| Notification::open(&dir, FILE_CHANGES)) else {
                    return false;
                };
                *files = reopened;
                true
            }
            Self::Folder { files, .. } => files.rearm(),
            Self::Taskband(registry) => registry.rearm(),
        }
    }
}

fn folder_path(source: Source) -> Option<PathBuf> {
    match source {
        Source::Config => Some(crate::config_dir()),
        Source::PinFolder => Some(pinned_dir()),
        Source::Taskband => None,
    }
}

#[derive(Default)]
pub(crate) struct Watches {
    entries: [Option<Watch>; 3],
    schedule: Schedule,
}

pub(crate) enum Wake {
    Again,
    Messages,
    Block,
}

impl Watches {
    pub(crate) fn new() -> Self {
        let _ = std::fs::create_dir_all(crate::config_dir());
        let mut watches = Self::default();
        for source in Source::ALL {
            watches.open(source);
        }
        watches
    }

    pub(crate) fn startup_locked(&mut self) {
        self.schedule.startup_locked(now());
    }

    fn open(&mut self, source: Source) -> bool {
        let watch = Watch::open(source);
        let armed = watch.is_some();
        self.entries[source as usize] = watch;
        if armed {
            self.schedule.watch_armed(source);
        } else {
            self.schedule.watch_failed(source, now());
        }
        armed
    }

    fn retire(&mut self, source: Source) {
        if self.entries[source as usize].take().is_some() {
            self.schedule.watch_failed(source, now());
        }
    }

    /// # Safety
    /// The bar must be live on the owning COM/GDI+ UI thread, with no STATE borrow held.
    pub(crate) unsafe fn wait(&mut self, hwnd: HWND) -> Wake {
        if self.schedule.next_deadline().is_some() {
            // SAFETY: retry has the same UI thread and bar requirements as wait.
            unsafe { self.retry(hwnd) };
        }
        let mut handles = [HANDLE::default(); 5];
        let mut owners = [Source::Config; 5];
        let mut count = 0;
        for source in Source::ALL {
            if let Some(watch) = &self.entries[source as usize] {
                for handle in watch.handles().into_iter().flatten() {
                    handles[count] = handle;
                    owners[count] = source;
                    count += 1;
                }
            }
        }
        if count == 0 {
            return Wake::Block;
        }

        // SAFETY: the slice contains live handles owned by entries throughout the wait.
        let result = unsafe {
            MsgWaitForMultipleObjectsEx(Some(&handles[..count]), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE).0
        };
        if wait_failed(result, count) {
            for source in Source::ALL {
                self.retire(source);
            }
            return Wake::Again;
        }

        let index = result.wrapping_sub(WAIT_OBJECT_0.0) as usize;
        let Some(&source) = owners[..count].get(index) else { return Wake::Messages };
        if let Some(watch) = self.entries[source as usize].as_mut() {
            if !watch.rearm(source, handles[index]) {
                self.retire(source);
            }
            // SAFETY: same bar and thread guarantees as wait; no STATE borrow is held.
            if unsafe { crate::reload(hwnd, !matches!(source, Source::Config)) } {
                self.schedule.startup_read_finished();
            }
            sync_timer(hwnd, self.schedule.next_deadline());
        }
        Wake::Again
    }

    /// # Safety
    /// Same live bar and thread invariants as wait.
    unsafe fn retry(&mut self, hwnd: HWND) {
        let tick = now();
        let recovered = Source::ALL.map(|source| self.schedule.watch_due(source, tick) && self.open(source));
        if recovered.into_iter().any(|armed| armed) {
            let pins = recovered[Source::PinFolder as usize] || recovered[Source::Taskband as usize];
            // SAFETY: the live bar is on the current UI thread and no STATE borrow is held.
            if unsafe { crate::reload(hwnd, pins) } {
                self.schedule.startup_read_finished();
            }
        }
        if self.schedule.take_startup_attempt(now()) {
            if let Ok(cfg) = crate::startup_config() {
                self.schedule.startup_read_finished();
                // SAFETY: the live bar is on the current UI thread and no STATE borrow is held.
                unsafe { crate::apply_config(hwnd, cfg, false) };
            }
        }
        sync_timer(hwnd, self.schedule.next_deadline());
    }
}

fn now() -> u64 {
    // SAFETY: GetTickCount64 takes no arguments and returns a monotonic tick count.
    unsafe { GetTickCount64() }
}

fn wait_failed(result: u32, count: usize) -> bool {
    result == WAIT_FAILED.0 || (result.wrapping_sub(WAIT_ABANDONED_0.0) as usize) < count
}

#[cfg(test)]
mod tests {
    #[test]
    fn rejects_failed_or_abandoned_waits() {
        assert!(super::wait_failed(u32::MAX, 2));
        assert!(super::wait_failed(0x81, 2));
        assert!(!super::wait_failed(2, 2));
    }
}
