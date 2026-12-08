//! A folder page's contents: the page opens at once with a placeholder, a one-shot listing
//! (`folder_list`) reads the folder off the UI thread, and its posted result replaces the
//! placeholder, but only on the page it was started for. Leaving the page, closing the popup or a
//! reload drops the listing, which cancels it.

use super::*;
use folder_list::{Entry, Outcome, Scan};
use popup_grid::GridPopup;
use popup_grid_model::{FolderContents, PageKind};
use tessera_core::FolderOpen;

/// What a folder page shows for a listing: its entries as tiles in the listed order, subfolders
/// opening in File Explorer and files in their app, or the unavailable state.
pub(crate) fn contents(outcome: Outcome) -> FolderContents {
    match outcome {
        Outcome::Unavailable => FolderContents::Unavailable,
        Outcome::Listed { folder, entries, limited } => {
            let items = entries.into_iter().filter_map(|e| entry(&folder, e)).collect();
            FolderContents::Loaded { items, limited }
        }
    }
}

/// The tile slot for `entry` of `folder`. None for a name that is not valid Unicode: the config's
/// paths are strings, so it could not be opened by the name it was listed under.
fn entry(folder: &Path, entry: Entry) -> Option<Slot> {
    let name = entry.name.into_string().ok()?;
    let path = folder.join(&name).into_os_string().into_string().ok()?;
    Some(if entry.is_folder {
        Slot::Folder { path, label: Some(name), open: FolderOpen::Explorer }
    } else {
        Slot::App { label: Some(file_label(&name).into()), path }
    })
}

/// A file's tile name: its full name, as File Explorer lists it, without the `.lnk` or `.url`
/// that File Explorer never shows on a shortcut.
fn file_label(name: &str) -> &str {
    let cut = name.len().saturating_sub(4);
    match (name.get(..cut), name.get(cut..)) {
        (Some(stem), Some(ext)) if !stem.is_empty() && [".lnk", ".url"].iter().any(|e| ext.eq_ignore_ascii_case(e)) => {
            stem
        }
        _ => name,
    }
}

impl GridPopup {
    /// The page token and path of the folder page shown, when it still waits for a listing that
    /// has not been started.
    pub(crate) fn wants_scan(&self) -> Option<(u64, String)> {
        let page = self.model.page()?;
        let PageKind::Folder { path, contents: FolderContents::Loading } = &page.kind else { return None };
        let token = page.folder_token?;
        (self.scan.as_ref().map(|(t, _)| *t) != Some(token)).then(|| (token, path.clone()))
    }

    /// Take the listing's result if it has come, for `notice` (the token a posted notice carried,
    /// or None for the listing in hand), and show it. True when the page changed.
    fn take_listing(&mut self, m: &popover::Px, notice: Option<u64>) -> bool {
        let Some((token, scan)) = self.scan.as_ref() else { return false };
        let token = *token;
        let Some(outcome) = scan.take(notice.unwrap_or(token)) else { return false };
        self.list(m, token, contents(outcome))
    }

    /// Show `contents` on the folder page whose token is `token`. A page where a key moved focus
    /// while it loaded keeps that focus; otherwise the first entry takes it, as the first tile
    /// does on any page, with the ring if a key showed it before. False for any other page: the
    /// result is dropped.
    pub(crate) fn list(&mut self, m: &popover::Px, token: u64, contents: FolderContents) -> bool {
        if !self.model.set_folder_contents(token, contents) {
            return false;
        }
        self.show_page(m, self.folder_key);
        true
    }
}

/// Start listing the folder page shown in popup `hwnd`, if it waits for one. A listing that cannot
/// start leaves the page unavailable.
///
/// # Safety
///
/// `hwnd` must be a live popup of this thread, with no STATE borrow held.
pub(crate) unsafe fn start(hwnd: HWND) {
    let failed = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let s = &mut *s;
        let (Some(g), Some(l)) = (s.popup_grid.as_mut(), s.popup_look.as_ref()) else { return false };
        if s.popup_hwnd != hwnd || popup::is_closing(hwnd) {
            return false;
        }
        let Some((token, path)) = g.wants_scan() else { return false };
        // Spawning the worker thread dispatches no messages, so the borrow may stay.
        match Scan::spawn(hwnd, token, path) {
            Ok(scan) => {
                g.scan = Some((token, scan));
                false
            }
            Err(_) => g.list(&l.st.m, token, FolderContents::Unavailable),
        }
    });
    if failed {
        popup_grid_page::changed(hwnd);
    }
}

/// A listing posted its result to popup `hwnd` (`notice`, its token), or the open slide ended
/// (None) and a result may wait: show it on the page it was started for, and fit the window to
/// it. A result that comes during the slide waits for its end, so the slide is not cut short.
///
/// # Safety
///
/// `hwnd` must be a live popup of this thread, with no STATE borrow held.
pub(crate) unsafe fn listed(hwnd: HWND, notice: Option<u64>) {
    if popover::motion::running(hwnd) || popup::is_closing(hwnd) {
        return;
    }
    let shown = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let s = &mut *s;
        let (Some(g), Some(l)) = (s.popup_grid.as_mut(), s.popup_look.as_ref()) else { return false };
        s.popup_hwnd == hwnd && g.take_listing(&l.st.m, notice)
    });
    if shown {
        popup_grid_page::changed(hwnd);
    }
}

#[cfg(test)]
#[path = "popup_folder_page_tests.rs"]
mod tests;
