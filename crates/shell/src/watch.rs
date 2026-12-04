//! Config and optional Windows pin watches on the bar's message loop.

mod folder;

use crate::watch_retry::{sync_timer, Schedule, Source};
use crate::winpins::watch::TaskbandWatch;
use crate::{apply_config, config_dir, load_config, startup_config, winpins, STATE};
use folder::{Change, FolderWatch};
use windows::Win32::Foundation::{HANDLE, HWND, WAIT_ABANDONED_0, WAIT_FAILED, WAIT_OBJECT_0};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::WindowsAndMessaging::{MsgWaitForMultipleObjectsEx, MWMO_INPUTAVAILABLE, QS_ALLINPUT};

enum Watch {
    Folder(FolderWatch),
    Taskband(TaskbandWatch),
}

impl Watch {
    fn open(source: Source) -> Option<Self> {
        match source {
            Source::Config => FolderWatch::open(&config_dir()).map(Self::Folder),
            Source::PinFolder => FolderWatch::open(&winpins::pinned_dir()).map(Self::Folder),
            Source::Taskband => TaskbandWatch::open().map(Self::Taskband),
        }
    }

    fn handles(&self) -> [Option<HANDLE>; 2] {
        match self {
            Self::Folder(folder) => folder.handles().map(Some),
            Self::Taskband(registry) => [Some(registry.handle()), None],
        }
    }

    fn rearm(&mut self, fired: HANDLE) -> Change {
        match self {
            Self::Folder(folder) => folder.rearm(fired),
            Self::Taskband(registry) => Change { changed: true, armed: registry.rearm() },
        }
    }
}

#[derive(Default)]
pub(crate) struct Watches {
    entries: [Option<Watch>; 3],
    schedule: Schedule,
    pins_enabled: bool,
}

pub(crate) enum Wake {
    Again,
    Messages,
    Block,
}

impl Watches {
    pub(crate) fn new() -> Self {
        let _ = std::fs::create_dir_all(config_dir());
        let mut watches = Self::default();
        watches.open(Source::Config);
        watches
    }

    pub(crate) fn set_pin_sync(&mut self, enabled: bool) {
        if self.pins_enabled == enabled {
            return;
        }
        self.pins_enabled = enabled;
        for source in Source::PINS {
            if enabled {
                self.open(source);
            } else {
                self.entries[source as usize] = None;
                self.schedule.reset_watch(source);
            }
        }
    }

    pub(crate) fn startup_locked(&mut self) {
        self.schedule.startup_locked(now());
    }

    fn open(&mut self, source: Source) -> bool {
        let watch = Watch::open(source);
        let armed = watch.is_some();
        self.entries[source as usize] = watch;
        if armed {
            self.schedule.watch_opened(source);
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
        if let Some(watch) = &mut self.entries[source as usize] {
            let Change { changed, armed } = watch.rearm(handles[index]);
            if !armed {
                self.retire(source);
            } else if changed {
                // A sibling event only re-arms the parent. It tells us nothing about the files watch.
                self.schedule.reset_watch(source);
            }
            if changed {
                // SAFETY: same bar and thread guarantees as wait; no STATE borrow is held.
                unsafe { self.reload(hwnd, !matches!(source, Source::Config)) };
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
            let pins = Source::PINS.into_iter().any(|source| recovered[source as usize]);
            // SAFETY: same bar and thread guarantees as retry; no STATE borrow is held.
            unsafe { self.reload(hwnd, pins) };
        }
        if self.schedule.take_startup_attempt(now()) {
            if let Ok(cfg) = startup_config() {
                self.schedule.startup_read_finished();
                self.set_pin_sync(cfg.taskbar.sync_windows_pins);
                // SAFETY: the live bar is on the current UI thread and no STATE borrow is held.
                unsafe { apply_config(hwnd, cfg, false) };
            }
        }
        sync_timer(hwnd, self.schedule.next_deadline());
    }

    /// # Safety
    /// Same live bar and thread invariants as wait.
    unsafe fn reload(&mut self, hwnd: HWND, pins_changed: bool) {
        if let Some(cfg) = load_config() {
            self.schedule.startup_read_finished();
            self.set_pin_sync(cfg.taskbar.sync_windows_pins);
            // SAFETY: the live bar is on the current UI thread and no STATE borrow is held.
            unsafe { apply_config(hwnd, cfg, pins_changed && self.pins_enabled) };
        } else if pins_changed && self.pins_enabled {
            let cfg = STATE.with(|s| s.borrow().cfg.clone());
            // SAFETY: the live bar is on the current UI thread and the STATE borrow has ended.
            unsafe { apply_config(hwnd, cfg, true) };
        }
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
    use super::*;

    #[test]
    fn rejects_failed_or_abandoned_waits() {
        assert!(wait_failed(u32::MAX, 2));
        assert!(wait_failed(0x81, 2));
        assert!(!wait_failed(2, 2));
    }

    #[test]
    fn disabling_pin_sync_cancels_only_pin_retries() {
        let mut watches = Watches { pins_enabled: true, ..Default::default() };
        for source in Source::PINS {
            watches.schedule.watch_failed(source, 0);
        }
        watches.schedule.watch_failed(Source::Config, 1_000);
        watches.set_pin_sync(false);
        assert_eq!(watches.schedule.next_deadline(), Some(3_000));
    }
}
