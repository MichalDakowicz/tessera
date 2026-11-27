//! Enabling `SE_SHUTDOWN_NAME` on tessera's own token before sleep, restart and shut down. The
//! result interpretation is pure and tested; the token calls never run in tests.

use super::*;
use windows::Win32::Foundation::{GetLastError, ERROR_NOT_ALL_ASSIGNED, WIN32_ERROR};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES,
    TOKEN_PRIVILEGES, TOKEN_QUERY,
};

/// Whether `AdjustTokenPrivileges` enabled the privilege: the call succeeded (`call_ok`) and
/// `GetLastError` read right after it is not `ERROR_NOT_ALL_ASSIGNED`, which the call reports
/// with success when the token does not hold the privilege at all.
fn privilege_enabled(call_ok: bool, last_error: WIN32_ERROR) -> bool {
    call_ok && last_error != ERROR_NOT_ALL_ASSIGNED
}

/// A process token handle, closed when dropped so every return path releases it.
struct Token(HANDLE);

impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful OpenProcessToken and is closed only here.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Enable `SE_SHUTDOWN_NAME` on this process's token, which sleep, restart and shut down need.
/// True only when the privilege is now enabled.
pub(super) unsafe fn enable_shutdown() -> bool {
    let mut raw = HANDLE::default();
    if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut raw).is_err() {
        return false;
    }
    let tok = Token(raw);
    let mut tp = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
    tp.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
    if LookupPrivilegeValueW(PCWSTR::null(), SE_SHUTDOWN_NAME, &mut tp.Privileges[0].Luid).is_err() {
        return false;
    }
    // SAFETY: `tp` holds one entry as PrivilegeCount says; no previous state is asked for.
    // GetLastError is read before any other call can overwrite it.
    let ok = AdjustTokenPrivileges(tok.0, false, Some(&tp), 0, None, None).is_ok();
    privilege_enabled(ok, GetLastError())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn privilege_result_proceeds_only_when_fully_assigned() {
        use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SUCCESS};
        assert!(privilege_enabled(true, ERROR_SUCCESS));
        assert!(!privilege_enabled(true, ERROR_NOT_ALL_ASSIGNED));
        assert!(!privilege_enabled(false, ERROR_ACCESS_DENIED));
        assert!(!privilege_enabled(false, ERROR_SUCCESS));
    }
}
