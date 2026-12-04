//! Recently opened files for the Start menu's "Recommended" list, read from the user's Windows
//! Recent folder (`%APPDATA%\Microsoft\Windows\Recent`) on the Start scan thread: the newest
//! shortcuts first, resolved to their targets, files only, one row per target, each with its
//! icon already scaled (see `start_recent_icon`). Honours the
//! Windows setting "Show recently opened items in Start" (`Start_TrackDocs`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

use windows::core::w;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

use super::start_ago::Clock;
use super::start_recent_icon::{icons, RecentIcon};
use super::start_recent_link::targets;
pub(super) use super::start_recent_path::local_file;

/// Rows in the Recommended list: three rows of two, as Windows shows.
pub(super) const MAX: usize = 6;
/// Shortcuts resolved at most to find `MAX` files: stale and duplicate ones are skipped.
const CANDIDATES: usize = 32;

/// A recent file: its name, its path (opened, and the icon's source), when it was opened and
/// its icon, made on the scan thread.
pub(super) struct Recent {
    pub(super) name: String,
    pub(super) path: String,
    pub(super) when: String,
    pub(super) icon: Option<RecentIcon>,
}

/// The newest recent files, at most `MAX`; empty when the menu closed meanwhile (`cancel`).
/// The caller checks `tracking` first. Only existing files on a local fixed drive are listed.
/// Icons are made at `px`, the row icon size.
pub(super) fn read(cancel: &AtomicBool, px: i32) -> Vec<Recent> {
    #[cfg(test)]
    let listing = super::start_apps::profile::measure(super::start_apps::profile::Phase::RecentListing);
    let cancelled = || cancel.load(Ordering::Relaxed);
    let Some(dir) = std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join(r"Microsoft\Windows\Recent")) else {
        return vec![];
    };
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    // Find data carries each shortcut's modified time, when its target was last opened. Cancel
    // is read before every entry, so a folder full of other files still stops at once.
    let shortcut = |e: std::fs::DirEntry| {
        let p = e.path();
        let lnk = p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk"));
        let m = e.metadata().ok().filter(|m| lnk && m.is_file())?;
        Some((m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64, p))
    };
    let Some(links) = until(rd.flatten(), shortcut, cancelled) else { return vec![] };
    let links = newest(links, CANDIDATES);
    #[cfg(test)]
    drop(listing);
    if cancelled() {
        return vec![];
    }
    // SAFETY: the scan thread; the apartment is left before returning, and the link object is
    // released inside `dedupe`, which consumes `targets`, before that. The icons are extracted
    // inside the apartment, off the UI thread.
    let (found, icons) = unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_err() {
            return vec![];
        }
        let found = {
            #[cfg(test)]
            let _timing = super::start_apps::profile::measure(super::start_apps::profile::Phase::RecentTargets);
            dedupe(targets(&links, cancel), MAX, cancelled)
        };
        let paths: Vec<&str> = found.iter().map(|(_, p)| p.as_str()).collect();
        let icons = icons(&paths, px, cancel);
        CoUninitialize();
        (found, icons)
    };
    if cancelled() {
        return vec![];
    }
    let clock = Clock::now();
    found.into_iter().zip(icons).map(|((t, path), icon)| recent(path, clock.text(t), icon)).collect()
}

/// Every item of `items` that `keep` maps to something, or `None` as soon as `cancelled`,
/// which is read before each item, whether `keep` takes it or not.
fn until<T, U>(
    items: impl Iterator<Item = T>,
    mut keep: impl FnMut(T) -> Option<U>,
    cancelled: impl Fn() -> bool,
) -> Option<Vec<U>> {
    let mut out = Vec::new();
    for item in items {
        if cancelled() {
            return None;
        }
        out.extend(keep(item));
    }
    (!cancelled()).then_some(out)
}

/// Whether Windows shows recently opened items in Start: on unless `Start_TrackDocs` is 0.
pub(super) fn tracking() -> bool {
    let (mut v, mut n) = (1u32, 4u32);
    // SAFETY: static terminated strings; `v` and `n` are live locals of the size passed.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"),
            w!("Start_TrackDocs"),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::from_mut(&mut v).cast()),
            Some(&mut n),
        )
    };
    rc.is_err() || v != 0
}

/// The `n` newest of `(time, path)`, newest first.
fn newest(mut links: Vec<(i64, PathBuf)>, n: usize) -> Vec<(i64, PathBuf)> {
    links.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
    links.truncate(n);
    links
}

/// One row per target (case-insensitive), first (newest) kept, at most `max`.
/// Stops early, with what it has, once `cancelled`. Check the cap before pulling the next
/// target: finding it may load every remaining shortcut if none of them point at a local file.
fn dedupe(
    mut found: impl Iterator<Item = (i64, String)>,
    max: usize,
    cancelled: impl Fn() -> bool,
) -> Vec<(i64, String)> {
    let mut seen: Vec<String> = Vec::with_capacity(max);
    let mut out = Vec::with_capacity(max);
    while out.len() < max {
        let Some((t, path)) = found.next() else { break };
        if cancelled() {
            break;
        }
        let key = path.to_lowercase();
        if !seen.contains(&key) {
            seen.push(key);
            out.push((t, path));
        }
    }
    out
}

fn recent(path: String, when: String, icon: Option<RecentIcon>) -> Recent {
    let name = Path::new(&path).file_name().map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
    Recent { name, path, when, icon }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_shortcuts_come_first() {
        let links = vec![(5, "a".into()), (9, "b".into()), (1, "c".into()), (7, "d".into())];
        let got: Vec<i64> = newest(links, 3).into_iter().map(|(t, _)| t).collect();
        assert_eq!(got, vec![9, 7, 5]);
        assert!(newest(vec![], 3).is_empty());
    }

    #[test]
    fn dedupe_keeps_tied_rows_and_stops_at_six() {
        // The resolver sees shortcuts in sorted order. Empty targets stand in for stale links.
        let links = [(9, "a"), (9, ""), (8, "A"), (8, "b"), (8, "c"), (7, "d"), (6, "e"), (5, ""), (4, "f"), (3, "")];
        let expected = [(9, "a"), (8, "b"), (8, "c"), (7, "d"), (6, "e"), (4, "f")];
        for (candidates, rows, reads) in [(&links[..], 6, 9), (&links[..8], 5, 8)] {
            let mut attempted = 0;
            let found = candidates.iter().filter_map(|&(t, p)| {
                attempted += 1;
                (!p.is_empty()).then(|| (t, p.to_owned()))
            });
            let selected = dedupe(found, MAX, || false);
            assert!(selected.iter().map(|(t, p)| (*t, p.as_str())).eq(expected[..rows].iter().copied()));
            assert_eq!(attempted, reads);
        }
    }

    #[test]
    fn rows_are_named_after_the_file() {
        let r = recent(r"C:\Users\me\Report.pdf".into(), "2h ago".into(), None);
        assert_eq!((r.name.as_str(), r.when.as_str()), ("Report.pdf", "2h ago"));
    }

    /// Entries the filter skips still count: a cancel lands before the next one is read.
    #[test]
    fn cancel_is_read_before_every_entry_even_skipped_ones() {
        let (reads, kept) = (std::cell::Cell::new(0), std::cell::Cell::new(0));
        let cancelled = || {
            reads.set(reads.get() + 1);
            reads.get() > 3
        };
        let skip_all = |_: i32| -> Option<i32> {
            kept.set(kept.get() + 1);
            None
        };
        assert_eq!(until(0..100, skip_all, cancelled), None);
        assert_eq!(kept.get(), 3, "three entries filtered, then the cancel stopped the walk");
    }

    #[test]
    fn cancel_stops_collecting_and_deduping() {
        assert_eq!(until(1..4, Some, || false), Some(vec![1, 2, 3]));
        assert_eq!(until(1..4, Some, || true), None);
        let calls = std::cell::Cell::new(0);
        let stop_after_two = || {
            calls.set(calls.get() + 1);
            calls.get() > 2
        };
        let found = [(3, "a"), (2, "b"), (1, "c")].map(|(t, p)| (t, p.to_string()));
        assert_eq!(dedupe(found.into_iter(), 6, stop_after_two).len(), 2);
    }
}
