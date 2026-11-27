//! Enabling `SE_SHUTDOWN_NAME` on tessera's own token for sleep, restart and shut down, and
//! putting it back as it was afterwards, unless the caller keeps it (see `keep`). The result
//! interpretation is pure and tested; the token calls never run in tests.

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

/// Whether `AdjustTokenPrivileges` changed anything that has to be put back: it lists in the
/// previous state only the privileges it modified, so none when it was already enabled.
fn restore_needed(prev: &TOKEN_PRIVILEGES) -> bool {
    prev.PrivilegeCount > 0
}

/// `SE_SHUTDOWN_NAME` enabled on this process's token for as long as this lives. Dropping it
/// puts the privilege back to the state it had before, so the resident shell does not keep it
/// after the action returns or fails. `keep` leaves it enabled instead.
pub(super) struct ShutdownPrivilege {
    tok: Token,
    prev: TOKEN_PRIVILEGES,
}

impl ShutdownPrivilege {
    /// Leave the privilege enabled and only close the token: after a successful restart, shut
    /// down or sign out the session is ending, and restoring it could race the system's own
    /// check (see `start_power::restore_after`).
    pub(super) fn keep(mut self) {
        self.prev.PrivilegeCount = 0;
    }
}

impl Drop for ShutdownPrivilege {
    fn drop(&mut self) {
        if restore_needed(&self.prev) {
            // SAFETY: the token is still open (fields drop after this) and `prev` is the
            // one-entry state AdjustTokenPrivileges filled in; no previous state is asked for.
            unsafe {
                let _ = AdjustTokenPrivileges(self.tok.0, false, Some(&self.prev), 0, None, None);
            }
        }
    }
}

/// Enable `SE_SHUTDOWN_NAME` on this process's token, which sleep, restart and shut down need.
/// `Some` only when the privilege is now enabled; keep it alive across the action.
pub(super) unsafe fn enable_shutdown() -> Option<ShutdownPrivilege> {
    let mut raw = HANDLE::default();
    OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut raw).ok()?;
    let tok = Token(raw);
    let mut tp = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
    tp.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
    LookupPrivilegeValueW(PCWSTR::null(), SE_SHUTDOWN_NAME, &mut tp.Privileges[0].Luid).ok()?;
    let mut prev = TOKEN_PRIVILEGES::default();
    let mut len = 0u32;
    let size = std::mem::size_of::<TOKEN_PRIVILEGES>() as u32;
    // SAFETY: `tp` holds one entry as PrivilegeCount says, and `prev` has room for the one entry
    // the call can modify. GetLastError is read before any other call can overwrite it.
    let ok = AdjustTokenPrivileges(tok.0, false, Some(&tp), size, Some(&mut prev), Some(&mut len)).is_ok();
    let enabled = privilege_enabled(ok, GetLastError());
    // Built even when not enabled, so whatever did change is put back as it drops.
    let guard = ShutdownPrivilege { tok, prev: if ok { prev } else { TOKEN_PRIVILEGES::default() } };
    enabled.then_some(guard)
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

    #[test]
    fn restores_only_a_privilege_the_call_changed() {
        assert!(!restore_needed(&TOKEN_PRIVILEGES::default()));
        assert!(restore_needed(&TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() }));
    }
}
