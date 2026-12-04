//! The power menu behind the Start footer's power button (sleep, restart, shut down) and the
//! account menu behind its account button (lock, sign out). What each action needs (a
//! confirmation, which call) is a pure table with tests; the Win32 calls sit in small functions
//! below it and are never reached from tests.

use super::*;
use windows::core::s;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Shutdown::{
    ExitWindowsEx, LockWorkStation, EWX_HYBRID_SHUTDOWN, EWX_LOGOFF, EWX_REBOOT, EWX_SHUTDOWN, EXIT_WINDOWS_FLAGS,
    SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_OTHER,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Power {
    Lock,
    SignOut,
    Sleep,
    Restart,
    ShutDown,
}

/// The Win32 call behind an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Call {
    Lock,
    Sleep,
    /// `ExitWindowsEx` with these flags.
    Exit {
        flags: EXIT_WINDOWS_FLAGS,
    },
}

impl Power {
    /// Menu order, as on the Windows Start menu's power button.
    const ALL: [Power; 5] = [Power::Lock, Power::SignOut, Power::Sleep, Power::Restart, Power::ShutDown];

    fn label(self) -> &'static str {
        match self {
            Power::Lock => "Lock",
            Power::SignOut => "Sign out",
            Power::Sleep => "Sleep",
            Power::Restart => "Restart",
            Power::ShutDown => "Shut down",
        }
    }

    /// Menu command id, from 1 so that 0 stays "menu cancelled".
    fn cmd(self) -> usize {
        Power::ALL.iter().position(|&p| p == self).map_or(0, |i| i + 1)
    }

    fn from_cmd(cmd: usize) -> Option<Power> {
        Power::ALL.get(cmd.checked_sub(1)?).copied()
    }

    /// The Yes/No question asked before acting; `None` acts at once.
    fn confirm(self) -> Option<&'static str> {
        match self {
            Power::SignOut => Some("Sign out now?"),
            Power::Restart => Some("Restart now?"),
            Power::ShutDown => Some("Shut down now?"),
            Power::Lock | Power::Sleep => None,
        }
    }

    fn call(self) -> Call {
        match self {
            Power::Lock => Call::Lock,
            Power::Sleep => Call::Sleep,
            Power::SignOut => Call::Exit { flags: EWX_LOGOFF },
            Power::Restart => Call::Exit { flags: EWX_REBOOT },
            // Hybrid keeps Fast Startup, as the Windows Start menu does.
            Power::ShutDown => Call::Exit { flags: EWX_SHUTDOWN | EWX_HYBRID_SHUTDOWN },
        }
    }

    /// Whether the action needs `SE_SHUTDOWN_NAME` enabled first; it is aborted if that fails.
    fn privileged(self) -> bool {
        matches!(self, Power::Sleep | Power::Restart | Power::ShutDown)
    }

    /// The warning shown when the privilege could not be enabled.
    fn denied(self) -> String {
        format!("Could not {}: permission denied", self.label().to_lowercase())
    }
}

/// The account button's menu, as on Windows: lock and sign out.
pub(super) const ACCOUNT: [Power; 2] = [Power::Lock, Power::SignOut];

/// The power button's menu: sleep, restart, shut down while the account button offers lock and
/// sign out, every action when the account is hidden so none becomes unreachable.
pub(super) fn power_items(account_shown: bool) -> &'static [Power] {
    if account_shown {
        &Power::ALL[ACCOUNT.len()..]
    } else {
        &Power::ALL
    }
}

/// Show a menu of `items` for the open Start menu `hwnd`, above `button` (client coordinates),
/// right-aligned to it when `right`, else left-aligned. On a choice, Start closes immediately
/// without fading, then the question (if any) is asked, then the action runs. No borrow is held
/// across `dark_menu::sync`, TrackPopupMenuEx, MessageBoxW or the action.
pub(super) unsafe fn menu(hwnd: HWND, button: RECT, items: &[Power], right: bool) {
    dark_menu::sync(STATE.with(|s| s.borrow().pal.dark));
    let Ok(menu) = CreatePopupMenu() else { return };
    for &p in items {
        let t = wide(p.label());
        let _ = AppendMenuW(menu, MF_STRING, p.cmd(), PCWSTR(t.as_ptr()));
    }
    let mut pts = [POINT { x: button.left, y: button.top }, POINT { x: button.right, y: button.bottom }];
    MapWindowPoints(Some(hwnd), None, &mut pts);
    let ex = RECT { left: pts[0].x, top: pts[0].y, right: pts[1].x, bottom: pts[1].y };
    let tpm = TPMPARAMS { cbSize: std::mem::size_of::<TPMPARAMS>() as u32, rcExclude: ex };
    let (align, x) = if right { (TPM_RIGHTALIGN, ex.right) } else { (TPM_LEFTALIGN, ex.left) };
    let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON | align | TPM_BOTTOMALIGN | TPM_VERTICAL;
    let cmd = TrackPopupMenuEx(menu, flags.0, x, ex.top, hwnd, Some(&tpm)).0 as usize;
    let _ = DestroyMenu(menu);
    let Some(action) = Power::from_cmd(cmd) else { return };
    let owner = GetWindow(hwnd, GW_OWNER).ok();
    dismiss_now(hwnd, focus::Close::Launch);
    if action.confirm().is_none_or(|q| confirmed(owner, q)) {
        act(action, owner);
    }
}

/// Whether to put the shutdown privilege back after `call` returned `ok`.
///
/// It is not documented whether `ExitWindowsEx` checks `SE_SHUTDOWN_NAME` only while the call
/// runs or again later, as it starts ending the session asynchronously. So after a successful
/// restart, shut down or sign out the privilege is left enabled: the session is ending and
/// taking it away could abort that. A failed call changed nothing, so it is restored.
/// `SetSuspendState` blocks until the machine resumes (or fails), so after sleep it is always
/// restored and the resident shell does not keep it.
fn restore_after(call: Call, ok: bool) -> bool {
    !(ok && matches!(call, Call::Exit { .. }))
}

/// Enable the privilege the action needs, run it, and put the privilege back as
/// `restore_after` says; when it cannot be enabled warn, owned by `owner` (the bar), and do
/// nothing else.
unsafe fn act(action: Power, owner: Option<HWND>) {
    let privilege = if action.privileged() {
        let Some(p) = start_privilege::enable_shutdown() else {
            let t = wide(&action.denied());
            // SAFETY: `t` is terminated and outlives the modal call; it pumps messages, no borrow is held.
            MessageBoxW(owner, PCWSTR(t.as_ptr()), w!("tessera"), MB_ICONWARNING | MB_OK | MB_SETFOREGROUND);
            return;
        };
        Some(p)
    } else {
        None
    };
    let call = action.call();
    let ok = run(call);
    match privilege {
        Some(p) if !restore_after(call, ok) => p.keep(),
        p => drop(p),
    }
}

/// Ask `question` with Yes and No, No the default. True only on Yes.
unsafe fn confirmed(owner: Option<HWND>, question: &str) -> bool {
    let t = wide(question);
    // SAFETY: `t` is terminated and outlives the modal call; it pumps messages, no borrow is held.
    let style = MB_ICONQUESTION | MB_YESNO | MB_DEFBUTTON2 | MB_SETFOREGROUND;
    MessageBoxW(owner, PCWSTR(t.as_ptr()), w!("tessera"), style) == IDYES
}

/// Perform `call`; true when the Win32 call reported success. Lock and the exit calls return
/// at once; sleep returns once the machine resumes. None needs state.
unsafe fn run(call: Call) -> bool {
    match call {
        Call::Lock => LockWorkStation().is_ok(),
        Call::Sleep => sleep(),
        Call::Exit { flags } => ExitWindowsEx(flags, SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED).is_ok(),
    }
}

/// `SetSuspendState(FALSE, FALSE, FALSE)` from powrprof.dll, loaded from System32 only for this
/// call so the resident shell does not map it. True when it reported success.
unsafe fn sleep() -> bool {
    let Ok(lib) = LoadLibraryExW(w!("powrprof.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return false };
    let ok = GetProcAddress(lib, s!("SetSuspendState")).is_some_and(|f| {
        // SAFETY: the export is `BOOLEAN WINAPI SetSuspendState(BOOLEAN, BOOLEAN, BOOLEAN)`.
        let f: unsafe extern "system" fn(u8, u8, u8) -> u8 = std::mem::transmute(f);
        f(0, 0, 0) != 0
    });
    let _ = FreeLibrary(lib);
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_commands_round_trip_and_zero_is_cancel() {
        for p in Power::ALL {
            assert_eq!(Power::from_cmd(p.cmd()), Some(p));
        }
        assert_eq!(Power::from_cmd(0), None);
        assert_eq!(Power::from_cmd(6), None);
        assert_eq!(Power::Lock.cmd(), 1);
        assert_eq!(Power::ShutDown.cmd(), 5);
    }

    #[test]
    fn account_menu_takes_lock_and_sign_out_from_the_power_menu() {
        use Power::*;
        assert_eq!(ACCOUNT, [Lock, SignOut]);
        assert_eq!(power_items(true), &[Sleep, Restart, ShutDown]);
        assert_eq!(power_items(false), &Power::ALL);
        // Sign out keeps its question from the account menu, lock acts at once.
        assert!(Lock.confirm().is_none() && SignOut.confirm().is_some());
    }

    #[test]
    fn confirms_sign_out_restart_and_shut_down_only() {
        assert_eq!(Power::Lock.confirm(), None);
        assert_eq!(Power::Sleep.confirm(), None);
        assert_eq!(Power::SignOut.confirm(), Some("Sign out now?"));
        assert_eq!(Power::Restart.confirm(), Some("Restart now?"));
        assert_eq!(Power::ShutDown.confirm(), Some("Shut down now?"));
    }

    #[test]
    fn dispatches_each_action_to_its_call() {
        assert_eq!(Power::Lock.call(), Call::Lock);
        assert_eq!(Power::Sleep.call(), Call::Sleep);
        assert_eq!(Power::SignOut.call(), Call::Exit { flags: EWX_LOGOFF });
        assert_eq!(Power::Restart.call(), Call::Exit { flags: EWX_REBOOT });
        let off = Call::Exit { flags: EXIT_WINDOWS_FLAGS(0x1 | 0x40_0000) };
        assert_eq!(Power::ShutDown.call(), off);
    }

    #[test]
    fn privilege_is_kept_only_after_a_successful_exit() {
        for p in [Power::SignOut, Power::Restart, Power::ShutDown] {
            assert!(!restore_after(p.call(), true), "{p:?} succeeded");
            assert!(restore_after(p.call(), false), "{p:?} failed");
        }
        // Sleep returns after resume: restored whether it worked or not.
        assert!(restore_after(Call::Sleep, true));
        assert!(restore_after(Call::Sleep, false));
        assert!(restore_after(Call::Lock, true));
    }

    #[test]
    fn sleep_restart_and_shut_down_need_the_privilege() {
        let needs: Vec<_> = Power::ALL.into_iter().filter(|p| p.privileged()).collect();
        assert_eq!(needs, [Power::Sleep, Power::Restart, Power::ShutDown]);
        assert_eq!(Power::ShutDown.denied(), "Could not shut down: permission denied");
        assert_eq!(Power::Sleep.denied(), "Could not sleep: permission denied");
    }
}
