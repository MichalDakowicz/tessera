//! Closing the Windows panel a status cell opened, and dismissing shell flyouts from the bar.
//!
//! Quick Settings and Notification Center belong to the shell (`ShellExperienceHost.exe`, or
//! `ShellHost.exe` on newer builds) and close themselves when they lose activation. Windows'
//! own taskbar is activated by every click, which is what dismisses them there. tessera's bar
//! is `WS_EX_NOACTIVATE`, so a click on it left the panel in the foreground, and launching the
//! panel's URI again does not close it.
//!
//! So a left press on the bar checks whether a shell flyout is the foreground window, and only
//! then makes the bar the foreground window (allowed: tessera received the press). The flyout
//! dismisses itself as for any click outside it, before the release launches anything, which
//! also lets Start open in front of it. A status cell whose panel was the one open at the press
//! then launches nothing, so a second click closes its panel, and any other cell launches its
//! own panel, switching. Without a flyout in front a press changes no activation.

use std::cell::Cell;

use super::*;

/// Processes that host the light-dismiss shell flyouts, by executable name.
const HOSTS: [&str; 2] = ["ShellExperienceHost.exe", "ShellHost.exe"];

/// The panel tessera last launched, and its window once a press has found it in front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Opened {
    pub uri: &'static str,
    pub window: Option<HWND>,
}

/// The foreground window at a left press on the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Front {
    /// No shell flyout is in front.
    Other,
    /// This shell flyout window is in front.
    Flyout(HWND),
}

thread_local! {
    static OPENED: Cell<Option<Opened>> = const { Cell::new(None) };
    /// The panel the last left press found open, if tessera opened it.
    static AT_PRESS: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// Which of tessera's panels a press with `front` found open, and what to remember after it.
///
/// The first flyout in front after a launch is taken to be that panel, and its window is kept
/// so the panel is still recognised when it is reopened some other way. A flyout that is not
/// that window is one tessera did not open. With no flyout in front a launched panel that was
/// never seen is forgotten: it closed before the next press.
pub(crate) fn seen(opened: Option<Opened>, front: Front) -> (Option<&'static str>, Option<Opened>) {
    match (opened, front) {
        (Some(o), Front::Flyout(w)) if o.window.is_none() => (Some(o.uri), Some(Opened { window: Some(w), ..o })),
        (Some(o), Front::Flyout(w)) if o.window == Some(w) => (Some(o.uri), Some(o)),
        (o, Front::Flyout(_)) => (None, o),
        (Some(o), Front::Other) if o.window.is_some() => (None, Some(o)),
        (_, Front::Other) => (None, None),
    }
}

/// Whether a click on a status cell whose panel is `uri` launches it. It does not when that
/// panel was open at the press: the press already dismissed it.
pub(crate) fn launches(open_at_press: Option<&'static str>, uri: &'static str) -> bool {
    open_at_press != Some(uri)
}

/// ASCII lower case of one UTF-16 unit.
fn lower(c: u16) -> u16 {
    if (u16::from(b'A')..=u16::from(b'Z')).contains(&c) {
        c + 32
    } else {
        c
    }
}

/// Whether the executable at `path` (UTF-16, no terminator) is a shell flyout host.
pub(crate) fn is_host(path: &[u16]) -> bool {
    let name = path.rsplit(|&c| c == u16::from(b'\\') || c == u16::from(b'/')).next().unwrap_or(&[]);
    HOSTS.iter().any(|h| h.len() == name.len() && h.encode_utf16().zip(name).all(|(a, &b)| lower(a) == lower(b)))
}

/// The foreground window if a shell flyout host owns it.
///
/// # Safety
///
/// Plain queries on the UI thread; they accept any handle. No messages are pumped.
unsafe fn flyout_in_front(bar: HWND) -> Option<HWND> {
    let h = GetForegroundWindow();
    if h.0.is_null() || h == bar {
        return None;
    }
    let mut pid = 0u32;
    // SAFETY: a stale handle leaves `pid` at zero.
    GetWindowThreadProcessId(h, Some(&mut pid));
    if pid == 0 || pid == GetCurrentProcessId() {
        return None;
    }
    let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut buf = [0u16; MAX_PATH as usize];
    let mut len = buf.len() as u32;
    // SAFETY: `buf` holds `len` units; the call writes at most that many and updates `len`.
    let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
    let _ = CloseHandle(p);
    (ok && is_host(&buf[..(len as usize).min(buf.len())])).then_some(h)
}

/// A left press on `bar`: note which of tessera's panels is open, and if any shell flyout is in
/// front, make the bar the foreground window so the flyout dismisses itself.
///
/// # Safety
///
/// `bar` must be the live bar window on the UI thread, with no `STATE` borrow held:
/// `SetForegroundWindow` sends activation messages.
pub(crate) unsafe fn press(bar: HWND) {
    let front = flyout_in_front(bar).map_or(Front::Other, Front::Flyout);
    let (open, opened) = seen(OPENED.get(), front);
    OPENED.set(opened);
    AT_PRESS.set(open);
    if front != Front::Other {
        let _ = SetForegroundWindow(bar);
    }
}

/// Whether a click on a status cell whose panel is `uri` should launch it, consuming the press.
pub(crate) fn click_launches(uri: &'static str) -> bool {
    launches(AT_PRESS.take(), uri)
}

/// The shell took `uri` (`Some`) or refused it (`None`, a Settings page opens instead).
pub(crate) fn launched(uri: Option<&'static str>) {
    OPENED.set(uri.map(|uri| Opened { uri, window: None }));
}

#[cfg(test)]
#[path = "status_panel_tests.rs"]
mod tests;
