//! Change notifications for the Windows taskbar's Taskband registry key.

use super::TASKBAND;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::CreateEventW;

pub(crate) struct TaskbandWatch {
    key: HKEY,
    event: HANDLE,
}

impl TaskbandWatch {
    pub(crate) fn open() -> Option<Self> {
        // SAFETY: TASKBAND is NUL-terminated and key is valid out storage. Both
        // handles go into Self on success; close the event if opening the key fails.
        unsafe {
            let event = CreateEventW(None, false, false, None).ok()?;
            let mut key = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, TASKBAND, None, KEY_NOTIFY, &mut key).is_err() {
                let _ = CloseHandle(event);
                return None;
            }
            let watch = Self { key, event };
            watch.rearm().then_some(watch)
        }
    }

    pub(crate) fn handle(&self) -> HANDLE {
        self.event
    }

    pub(crate) fn rearm(&self) -> bool {
        // SAFETY: Self owns the local key and event on the registering UI thread.
        unsafe { RegNotifyChangeKeyValue(self.key, false, REG_NOTIFY_CHANGE_LAST_SET, Some(self.event), true).is_ok() }
    }
}

impl Drop for TaskbandWatch {
    fn drop(&mut self) {
        // SAFETY: Self owns both handles. Close the key first to retire its event registration.
        unsafe {
            let _ = RegCloseKey(self.key);
            let _ = CloseHandle(self.event);
        }
    }
}
