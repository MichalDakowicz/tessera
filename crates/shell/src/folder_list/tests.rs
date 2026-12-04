use std::cell::Cell;

use super::*;
use windows::Win32::Foundation::ERROR_ACCESS_DENIED;
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DEVICE, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
    FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT,
};

const DIR: u32 = FILE_ATTRIBUTE_DIRECTORY.0;
const FILE: u32 = FILE_ATTRIBUTE_NORMAL.0;
const UNSAFE_ATTRS: [u32; 5] = [
    FILE_ATTRIBUTE_DEVICE.0,
    FILE_ATTRIBUTE_OFFLINE.0,
    FILE_ATTRIBUTE_RECALL_ON_OPEN.0,
    FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0,
    FILE_ATTRIBUTE_REPARSE_POINT.0,
];

fn raw(name: &str, attrs: u32) -> WIN32_FIND_DATAW {
    let mut data = WIN32_FIND_DATAW { dwFileAttributes: attrs, ..Default::default() };
    for (dst, src) in data.cFileName.iter_mut().zip(name.encode_utf16()) {
        *dst = src;
    }
    data
}

#[test]
fn filtering_keeps_plain_entries_in_case_insensitive_natural_order() {
    let listed = [
        ("z10.txt", FILE),
        ("Z2.txt", FILE),
        ("B10", DIR),
        ("b2", DIR),
        ("a.txt", FILE),
        (".", DIR),
        ("..", DIR),
        ("hidden", FILE_ATTRIBUTE_HIDDEN.0),
        ("system", DIR | FILE_ATTRIBUTE_SYSTEM.0),
    ];
    let raw = listed
        .into_iter()
        .map(|(name, attrs)| Ok(raw(name, attrs)))
        .chain(UNSAFE_ATTRS.into_iter().map(|a| Ok(raw("unsafe", a))));
    let Some(Outcome::Listed { entries, limited: false, .. }) = collect(Path::new(r"C:\"), raw, &|| false) else {
        panic!("expected a complete listing");
    };
    let names: Vec<_> = entries.iter().map(|e| (e.name.to_str().unwrap(), e.is_folder)).collect();
    assert_eq!(names, [("b2", true), ("B10", true), ("a.txt", false), ("Z2.txt", false), ("z10.txt", false)]);
}

struct FakeSearch<'a>(&'a Cell<bool>);

impl Drop for FakeSearch<'_> {
    fn drop(&mut self) {
        self.0.set(true);
    }
}

#[test]
fn caps_raw_children_before_filtering_and_releases_the_search() {
    for (total, limited) in [(0, false), (LIMIT, false), (LIMIT * 2, true)] {
        let closed = Cell::new(false);
        let inspected = Cell::new(0);
        let search = FakeSearch(&closed);
        let inspected_ref = &inspected;
        let raw = (0..total).map(move |_| {
            let _ = &search;
            inspected_ref.set(inspected_ref.get() + 1);
            Ok(raw("hidden", FILE_ATTRIBUTE_HIDDEN.0))
        });
        let Some(Outcome::Listed { entries, limited: got, .. }) = collect(Path::new(r"C:\"), raw, &|| false) else {
            panic!("expected a listing");
        };
        assert!(closed.get());
        assert!(entries.is_empty());
        assert_eq!(got, limited);
        assert_eq!(inspected.get(), total.min(LIMIT + 1));
    }
}

#[test]
fn cancellation_drops_an_unfinished_search() {
    let cancelled = Cell::new(false);
    let closed = Cell::new(false);
    let search = FakeSearch(&closed);
    let cancel = &cancelled;
    let raw = std::iter::from_fn(move || {
        let _ = &search;
        assert!(!cancel.replace(true));
        Some(Ok(raw("first", FILE)))
    });
    assert!(collect(Path::new(r"C:\"), raw, &|| cancelled.get()).is_none());
    assert!(closed.get());
}

#[test]
fn errors_are_unavailable_and_stale_notices_do_not_take_the_result() {
    let raw = std::iter::once(Err(ERROR_ACCESS_DENIED.to_hresult().into()));
    assert!(matches!(collect(Path::new(r"C:\"), raw, &|| false), Some(Outcome::Unavailable)));
    let (send, result) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let scan = Scan { token: 2, cancel: Arc::clone(&cancel), result };
    send.send(Outcome::Unavailable).unwrap();
    assert!(scan.take(1).is_none());
    assert!(matches!(scan.take(2), Some(Outcome::Unavailable)));
    drop(scan);
    assert!(cancel.load(Ordering::Relaxed));
}

#[test]
fn lists_a_real_local_directory_and_treats_files_as_unavailable() {
    let path = env!("CARGO_MANIFEST_DIR");
    let Some(Outcome::Listed { folder, entries, limited: false }) = read(path, &|| false) else {
        panic!("expected the local crate directory");
    };
    assert_eq!(folder, Path::new(path));
    assert!(entries.iter().any(|e| e.name == "Cargo.toml" && !e.is_folder));
    assert!(matches!(read(concat!(env!("CARGO_MANIFEST_DIR"), r"\Cargo.toml"), &|| false), Some(Outcome::Unavailable)));
}

#[test]
fn unterminated_entry_is_unavailable() {
    let mut entry = raw("broken", FILE);
    entry.cFileName.fill(u16::from(b'x'));
    let raw = std::iter::once(Ok(entry));
    assert!(matches!(collect(Path::new(r"C:\"), raw, &|| false), Some(Outcome::Unavailable)));
}

#[test]
fn worker_posts_the_page_token_and_exits() {
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, PeekMessageW, HWND_MESSAGE, MSG, PM_REMOVE, WINDOW_EX_STYLE, WINDOW_STYLE,
    };

    // SAFETY: STATIC is a system class. The message-only window belongs to this test thread.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            None,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )
    }
    .unwrap();

    let token = 0x89ab_cdef_fedc_ba98;
    let spawned = Scan::spawn_worker(window, token, env!("CARGO_MANIFEST_DIR").to_owned());
    let finished = spawned.map(|(scan, worker)| (scan, worker.join()));
    let mut notice = MSG::default();
    // SAFETY: notice is writable and the window stays live until after the queue read.
    let posted = unsafe { PeekMessageW(&mut notice, Some(window), WM_FOLDER_LIST, WM_FOLDER_LIST, PM_REMOVE) };
    // SAFETY: this test thread owns the live message-only window.
    unsafe { DestroyWindow(window) }.unwrap();

    let (scan, joined) = finished.unwrap();
    joined.unwrap();
    assert!(posted.as_bool());
    assert_eq!(notice.wParam.0, 0xfedc_ba98);
    assert_eq!(notice.lParam.0 as u32, 0x89ab_cdef);
    let received = (u64::from(notice.lParam.0 as u32) << 32) | u64::from(notice.wParam.0 as u32);
    assert!(matches!(scan.take(received), Some(Outcome::Listed { .. })));
}
