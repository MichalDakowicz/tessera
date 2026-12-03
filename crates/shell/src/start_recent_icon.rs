//! Recent file icons, extracted and scaled on the Start scan thread (see `start_recent`) and
//! handed to the menu as finished bitmaps, so the UI thread only blends them. A GDI bitmap
//! belongs to the process, not the thread that made it. A cloud file (OneDrive placeholder) is
//! never opened for its icon: it gets its type's icon by extension, so nothing is downloaded.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::core::PCWSTR;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::UI::Shell::{
    SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_USEFILEATTRIBUTES, SIID_DOCNOASSOC,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};

use super::start_recent_path::{local, Local};
use super::{file_icon, logo, stock_icon, wide};

/// A recent file's icon, scaled once to the size its row draws at.
pub(super) struct RecentIcon(logo::Img);

// SAFETY: the DIB section is owned by this value alone, selected into no DC once made, and GDI
// objects are usable from any thread of the process; it is only drawn on the UI thread.
unsafe impl Send for RecentIcon {}

impl RecentIcon {
    /// Draw at `px` in `row`, `left_pad` in and centred down; nothing when made at another size.
    ///
    /// # Safety
    ///
    /// `dc` is a live paint DC on the UI thread.
    pub(super) unsafe fn draw(&self, dc: HDC, row: &RECT, px: i32, left_pad: i32) {
        if self.0.px == px {
            logo::draw(dc, &self.0, row.left + left_pad, row.top + (row.bottom - row.top - px) / 2);
        }
    }
}

/// The icons of `paths` at `px`, in order, each `None` when none could be made. Stops, leaving
/// the rest `None`, once `cancel` is set; it is read before every extraction.
pub(super) fn icons(paths: &[&str], px: i32, cancel: &AtomicBool) -> Vec<Option<RecentIcon>> {
    #[cfg(test)]
    let _timing = super::start_apps::profile::measure(super::start_apps::profile::Phase::RecentIcons);
    // SAFETY: the scan thread has COM initialized for the call, and every path was just checked
    // to be a local file with no redirecting reparse point (see `start_recent_path`).
    each_until(paths, |p| unsafe { extract(p, px) }, || cancel.load(Ordering::Relaxed))
}

/// `make` of each item, or `None` for it and every later one once `cancelled`.
fn each_until<T, U>(
    items: &[T],
    mut make: impl FnMut(&T) -> Option<U>,
    cancelled: impl Fn() -> bool,
) -> Vec<Option<U>> {
    let mut stop = false;
    items
        .iter()
        .map(|item| {
            stop = stop || cancelled();
            if stop {
                None
            } else {
                make(item)
            }
        })
        .collect()
}

/// The file's shell icon (by extension for a cloud file, or one that no longer checks out), or
/// the stock document icon, scaled to `px`; the handle is freed.
unsafe fn extract(path: &str, px: i32) -> Option<RecentIcon> {
    let mut icon = match local(path) {
        Some(Local::Plain) => file_icon(Path::new(path)),
        _ => type_icon(path),
    };
    if icon.is_invalid() {
        icon = stock_icon(SIID_DOCNOASSOC);
    }
    let img = logo::from_hicon(icon, px);
    if !icon.is_invalid() {
        // SAFETY: both lookups hand over an owned HICON, used no more after scaling.
        let _ = DestroyIcon(icon);
    }
    img.map(RecentIcon)
}

/// The icon Windows shows for the file's type, from its name alone: `SHGFI_USEFILEATTRIBUTES`
/// with only the file name passed, so the file is not opened, read or hydrated.
///
/// # Safety
///
/// The returned `HICON` (when valid) is owned by the caller and must be freed with `DestroyIcon`.
unsafe fn type_icon(path: &str) -> HICON {
    let name = Path::new(path).file_name().map(|n| wide(&n.to_string_lossy())).unwrap_or_else(|| vec![0]);
    let mut info = SHFILEINFOW::default();
    SHGetFileInfoW(
        PCWSTR(name.as_ptr()),
        FILE_ATTRIBUTE_NORMAL,
        Some(&mut info),
        std::mem::size_of::<SHFILEINFOW>() as u32,
        SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES,
    );
    info.hIcon
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extraction_stops_at_a_cancel() {
        let calls = std::cell::Cell::new(0);
        let cancelled = || {
            calls.set(calls.get() + 1);
            calls.get() > 2
        };
        let made = std::cell::Cell::new(0);
        let got = each_until(
            &[1, 2, 3, 4],
            |&i| {
                made.set(made.get() + 1);
                Some(i)
            },
            cancelled,
        );
        assert_eq!(got, vec![Some(1), Some(2), None, None]);
        assert_eq!(made.get(), 2, "nothing is extracted after the cancel");
    }

    #[test]
    fn icons_can_be_handed_across_threads() {
        fn send<T: Send>() {}
        send::<RecentIcon>();
        send::<super::super::start_scan::Batch>();
    }
}
