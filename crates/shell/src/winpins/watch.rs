use super::*;

/// Change notifications for the pinned shortcuts folder and the Taskband key.
pub struct Watch {
    dir: HANDLE,
    reg_event: HANDLE,
    key: HKEY,
}

struct DirGuard(HANDLE);
impl Drop for DirGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = FindCloseChangeNotification(self.0);
        }
    }
}
struct EventGuard(HANDLE);
impl Drop for EventGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl Watch {
    /// # Safety
    ///
    /// Creates `dir`, `reg_event`, and `key` handles owned by `Watch` and closed in `Drop`; `d` is
    /// NUL-terminated for `FindFirstChangeNotificationW`.
    pub unsafe fn new() -> Option<Watch> {
        let d: Vec<u16> = pinned_dir().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
        let dir = FindFirstChangeNotificationW(
            PCWSTR(d.as_ptr()),
            false,
            FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME,
        )
        .ok()?;
        let dir = DirGuard(dir);
        let reg_event = EventGuard(CreateEventW(None, false, false, None).ok()?);
        let mut key = HKEY::default();
        RegOpenKeyExW(HKEY_CURRENT_USER, TASKBAND, None, KEY_NOTIFY, &mut key).ok().ok()?;
        let w = Watch { dir: dir.0, reg_event: reg_event.0, key };
        std::mem::forget(dir);
        std::mem::forget(reg_event);
        if !w.rearm_reg() {
            return None;
        }
        Some(w)
    }

    /// # Safety
    ///
    /// `self.key` and `self.reg_event` are live handles owned by `Watch` until `Drop`.
    unsafe fn rearm_reg(&self) -> bool {
        RegNotifyChangeKeyValue(self.key, false, REG_NOTIFY_CHANGE_LAST_SET, Some(self.reg_event), true).is_ok()
    }

    pub fn handles(&self) -> [HANDLE; 2] {
        [self.dir, self.reg_event]
    }

    /// Call after one of the handles fired.
    ///
    /// # Safety
    ///
    /// `self.dir`, `self.reg_event`, and `self.key` are live handles owned by `Watch`; `which` is
    /// one of `self.handles()`.
    pub unsafe fn rearm(&self, which: HANDLE) -> bool {
        if which == self.dir {
            FindNextChangeNotification(self.dir).is_ok()
        } else {
            self.rearm_reg()
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: `dir`, `reg_event`, and `key` are live handles owned by `Watch` and closed once.
        unsafe {
            let _ = FindCloseChangeNotification(self.dir);
            let _ = CloseHandle(self.reg_event);
            let _ = RegCloseKey(self.key);
        }
    }
}
