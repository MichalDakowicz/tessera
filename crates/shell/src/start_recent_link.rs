//! Recent shortcut targets for the Start menu's Recommended list (see `start_recent`): each
//! shortcut resolved without UI, search or network, and kept only when it points at an existing
//! file on a local fixed drive, reached without a redirecting reparse point (cloud files are
//! allowed, see `start_recent_path`). Nothing here touches a share or a device path.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{HWND, MAX_PATH};
use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
use windows::Win32::UI::Shell::{
    IShellLinkW, ShellLink, SLR_NOLINKINFO, SLR_NOSEARCH, SLR_NOTRACK, SLR_NOUPDATE, SLR_NO_UI,
};

use super::start_recent_path::local_file;
use super::wide;

/// `IShellLink::Resolve` flags: no UI, no search, no link tracking or link info, no rewrite of
/// the shortcut, and a 1 ms timeout in the high word (honoured with `SLR_NO_UI`).
const RESOLVE: u32 =
    (SLR_NO_UI.0 | SLR_NOSEARCH.0 | SLR_NOTRACK.0 | SLR_NOLINKINFO.0 | SLR_NOUPDATE.0) as u32 | (1 << 16);

/// The local file targets of `links`, in order. Lazy, so resolving stops once enough are found,
/// and it stops at once when `cancel` is set.
///
/// # Safety
///
/// COM must be initialized on this thread for as long as the iterator is used.
pub(super) unsafe fn targets<'a>(
    links: &'a [(i64, PathBuf)],
    cancel: &'a AtomicBool,
) -> impl Iterator<Item = (i64, String)> + 'a {
    let link: Option<IShellLinkW> = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok();
    let file: Option<IPersistFile> = link.as_ref().and_then(|link| link.cast().ok());
    links.iter().take_while(move |_| !cancel.load(Ordering::Relaxed)).filter_map(move |(t, p)| {
        // SAFETY: COM is live per the contract; the path buffers outlive each call.
        let target = unsafe { target(link.as_ref()?, file.as_ref()?, p)? };
        Some((*t, target))
    })
}

/// The local file a shortcut points at. The stored path must already be a local file reached
/// without a redirecting reparse point (see `start_recent_path`), so a link to a share, a mapped
/// drive, a device or anything behind a symbolic link or junction is dropped before `Resolve`
/// can reach for it, and the resolved path is checked the same way again.
///
/// `Resolve` runs with `SLR_NOSEARCH | SLR_NOTRACK`, so a target that moved is not looked for:
/// its shortcut is dropped rather than recovered. Searching or link tracking could walk other
/// drives or ask the tracking service about a share, which the scan never does.
unsafe fn target(link: &IShellLinkW, file: &IPersistFile, lnk: &Path) -> Option<String> {
    let path = wide(&lnk.to_string_lossy());
    {
        #[cfg(test)]
        let _timing = super::start_apps::profile::measure(super::start_apps::profile::Phase::RecentLoad);
        file.Load(PCWSTR(path.as_ptr()), STGM_READ).ok()?;
    }
    if !path_of(link).is_some_and(|p| local_file(&p)) {
        return None;
    }
    // A failed resolve leaves the stored path, which was just checked and is checked again.
    {
        #[cfg(test)]
        let _timing = super::start_apps::profile::measure(super::start_apps::profile::Phase::RecentResolve);
        let _ = link.Resolve(HWND::default(), RESOLVE);
    }
    path_of(link).filter(|p| local_file(p))
}

/// The path the shortcut holds, environment strings expanded; no resolving.
unsafe fn path_of(link: &IShellLinkW) -> Option<String> {
    #[cfg(test)]
    let _timing = super::start_apps::profile::measure(super::start_apps::profile::Phase::RecentGetPath);
    let mut buf = [0u16; MAX_PATH as usize];
    link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    (n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
}
