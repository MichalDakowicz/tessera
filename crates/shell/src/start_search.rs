//! Start menu search: indexing installed apps and user folders, and ranking matches. Pure
//! functions over `Entry`, no window state.

use std::fs::{DirEntry, Metadata};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

use tessera_core::SearchSort;
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

const MAX_FILES: usize = 150_000;
pub(super) const APPS_FOLDER: &str = r"shell:AppsFolder\";

pub(super) struct Entry {
    pub(super) name: String,
    pub(super) lname: String,
    pub(super) path: String,
    pub(super) is_app: bool,
    pub(super) mtime: u64,
    pub(super) size: u64,
}

impl Entry {
    pub(super) fn shell_app(name: String, aumid: &str) -> Self {
        Self {
            lname: name.to_lowercase(),
            name,
            path: format!("{APPS_FOLDER}{aumid}"),
            is_app: true,
            mtime: 0,
            size: 0,
        }
    }

    pub(super) fn aumid(&self) -> Option<&str> {
        self.path.strip_prefix(APPS_FOLDER)
    }
}

// ---------------------------------------------------------------- indexing

fn target_metadata(entry: &DirEntry, path: &Path) -> Option<Metadata> {
    // Windows already returned size and timestamps with read_dir. Follow reparse points
    // through the path so links still use their target's size and modified time.
    match entry.metadata() {
        Ok(metadata) if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 => Some(metadata),
        _ => path.metadata().ok(),
    }
}

fn entry(path: &Path, is_app: bool, metadata: Option<Metadata>) -> Option<Entry> {
    let name = if is_app { path.file_stem()? } else { path.file_name()? }.to_string_lossy().into_owned();
    let (mtime, size) = metadata
        .map(|m| {
            (m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs()), m.len())
        })
        .unwrap_or((0, 0));
    Some(Entry { lname: name.to_lowercase(), name, path: path.to_string_lossy().into_owned(), is_app, mtime, size })
}

pub(super) fn scan_apps(cancel: &AtomicBool) -> Option<Vec<Entry>> {
    let mut roots = vec![];
    if let Some(p) = std::env::var_os("ProgramData") {
        roots.push(PathBuf::from(p).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Some(p) = std::env::var_os("APPDATA") {
        roots.push(PathBuf::from(p).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    let mut out = vec![];
    let mut stack: Vec<(PathBuf, u32)> = roots.into_iter().map(|r| (r, 0)).collect();
    while let Some((dir, depth)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let p = e.path();
            let metadata = target_metadata(&e, &p);
            if metadata.as_ref().is_some_and(Metadata::is_dir) {
                if depth < 5 {
                    stack.push((p, depth + 1));
                }
                continue;
            }
            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if matches!(ext.as_str(), "lnk" | "exe" | "url")
                && !p.to_string_lossy().to_lowercase().contains("uninstall")
            {
                out.extend(entry(&p, true, metadata));
            }
        }
    }
    Some(out)
}

pub(super) fn scan_files(roots: Vec<String>, cancel: &AtomicBool) -> Option<Vec<Entry>> {
    let mut out = vec![];
    let mut stack: Vec<(PathBuf, u32)> = roots.into_iter().map(|r| (PathBuf::from(r), 0)).collect();
    while let Some((dir, depth)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            if out.len() >= MAX_FILES {
                return Some(out);
            }
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name == "node_modules" || name == "target" || name == "$RECYCLE.BIN" {
                continue;
            }
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir && depth < 8 {
                stack.push((p.clone(), depth + 1));
            }
            // Directory records can report a zero size even when a path lookup reports
            // allocated space. Preserve the size used for ranking directory rows.
            let metadata = if is_dir { p.metadata().ok() } else { target_metadata(&e, &p) };
            out.extend(entry(&p, false, metadata));
        }
    }
    if cancel.load(Ordering::Relaxed) {
        None
    } else {
        Some(out)
    }
}

// ---------------------------------------------------------------- search

fn subsequence(hay: &str, needle: &str) -> bool {
    let mut it = hay.chars();
    needle.chars().all(|c| it.any(|h| h == c))
}

fn score_word(e: &Entry, q: &str) -> Option<i32> {
    let n = &e.lname;
    let base = if n == q {
        1000
    } else if n.starts_with(q) {
        800
    } else if n.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(q)) {
        600
    } else if n.contains(q) {
        400
    } else if q.len() >= 3 && subsequence(n, q) {
        200
    } else {
        // A packaged app's name is localized, but its package name can match English queries.
        if !super::start_apps::alias_matches(e, q) {
            return None;
        }
        300
    };
    Some(base)
}

fn score(e: &Entry, words: &[&str]) -> Option<i32> {
    let mut total = 0;
    for w in words {
        total += score_word(e, w)?;
    }
    Some(total / words.len() as i32 + if e.is_app { 150 } else { 0 } - (e.lname.len() as i32).min(100) / 4)
}

pub(super) fn search(index: &[Entry], query: &str, sort: SearchSort, limit: usize) -> Vec<usize> {
    let q = query.to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    if words.is_empty() {
        return vec![];
    }
    let mut hits: Vec<(usize, i32)> =
        index.iter().enumerate().filter_map(|(i, e)| score(e, &words).map(|s| (i, s))).collect();
    match sort {
        SearchSort::Relevance => hits.sort_by_key(|a| std::cmp::Reverse(a.1)),
        SearchSort::Name => hits.sort_by(|a, b| index[a.0].lname.cmp(&index[b.0].lname)),
        SearchSort::Recent | SearchSort::Modified => hits.sort_by(|a, b| index[b.0].mtime.cmp(&index[a.0].mtime)),
        SearchSort::Size => hits.sort_by(|a, b| index[b.0].size.cmp(&index[a.0].size)),
    }
    hits.truncate(limit);
    hits.into_iter().map(|h| h.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> Entry {
        Entry { lname: name.to_lowercase(), name: name.into(), path: String::new(), is_app: true, mtime: 0, size: 0 }
    }

    #[test]
    fn cancelled_scan_returns_no_results() {
        assert!(scan_files(vec![], &AtomicBool::new(true)).is_none());
        assert!(scan_files(vec![], &AtomicBool::new(false)).is_some());
    }

    #[test]
    fn indexed_directory_uses_path_size() {
        let root = env!("CARGO_MANIFEST_DIR");
        let src = Path::new(root).join("src");
        let entries = scan_files(vec![root.into()], &AtomicBool::new(false)).unwrap();
        let directory = entries.iter().find(|entry| Path::new(&entry.path) == src).unwrap();
        assert_eq!(directory.size, src.metadata().unwrap().len());
    }

    #[test]
    fn exact_beats_prefix_beats_substring() {
        let idx = [app("Notepad++"), app("Pad"), app("Keypad"), app("Zzz")];
        let r = search(&idx, "pad", SearchSort::Relevance, 10);
        assert_eq!(r, vec![1, 2, 0]);
    }

    #[test]
    fn empty_query_matches_nothing() {
        assert!(search(&[app("a")], "  ", SearchSort::Relevance, 5).is_empty());
    }

    #[test]
    fn finds_localized_calculator_by_package_name() {
        let idx =
            [Entry::shell_app("Kalkulator".into(), "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"), app("Calendar")];
        assert_eq!(search(&idx, "cal", SearchSort::Relevance, 10), vec![1, 0]);
        assert!(search(&idx, "microsoft", SearchSort::Relevance, 10).is_empty());
        assert!(search(&idx, "win", SearchSort::Relevance, 10).is_empty());
    }
}
