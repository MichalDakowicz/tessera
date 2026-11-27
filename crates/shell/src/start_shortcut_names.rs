//! Resolve sibling shortcuts' localized names through one Shell folder binding.

use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx};
use windows::Win32::UI::Shell::Common::{ITEMIDLIST, STRRET};
use windows::Win32::UI::Shell::{
    BHID_SFObject, IShellFolder, IShellItem, SHCreateItemFromParsingName, StrRetToStrW, SHGDN_NORMAL,
    SIGDN_NORMALDISPLAY,
};

use super::{item_name, shell_string, wide};

/// Only the current directory's binding is kept, for this scan's COM apartment.
#[derive(Default)]
pub(super) struct ShortcutNames(Option<(PathBuf, IShellFolder)>);

impl ShortcutNames {
    /// The caller must keep COM initialized until this binding is dropped.
    pub(super) unsafe fn get(&mut self, path: &str) -> Option<String> {
        #[cfg(test)]
        let _timing = super::profile::measure(super::profile::Phase::LocalizedNames);
        self.relative_display_name(Path::new(path)).or_else(|| absolute_display_name(path))
    }

    unsafe fn relative_display_name(&mut self, path: &Path) -> Option<String> {
        let parent = path.parent()?;
        if !self.0.as_ref().is_some_and(|(bound, _)| bound == parent) {
            // SAFETY: this scan owns the COM apartment and the binding.
            let item = shell_item(&parent.to_string_lossy())?;
            let folder = item.BindToHandler(None::<&IBindCtx>, &BHID_SFObject).ok()?;
            self.0 = Some((parent.to_owned(), folder));
        }
        let (_, folder) = self.0.as_ref()?;
        let child = wide(&path.file_name()?.to_string_lossy());
        let mut pidl = null_mut();
        // SAFETY: the input is terminated and the output receives a child PIDL owned by this scan.
        folder
            .ParseDisplayName(HWND::default(), None::<&IBindCtx>, PCWSTR(child.as_ptr()), None, &mut pidl, null_mut())
            .ok()?;
        if pidl.is_null() {
            return None;
        }
        let name = folder_name(folder, pidl);
        CoTaskMemFree(Some(pidl.cast()));
        name
    }
}

pub(super) unsafe fn absolute_display_name(path: &str) -> Option<String> {
    item_name(&shell_item(path)?, SIGDN_NORMALDISPLAY)
}

unsafe fn shell_item(path: &str) -> Option<IShellItem> {
    let path = wide(path);
    // SAFETY: COM is initialized on this thread and the path is NUL-terminated.
    SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None::<&IBindCtx>).ok()
}

unsafe fn folder_name(folder: &IShellFolder, pidl: *const ITEMIDLIST) -> Option<String> {
    // SAFETY: the PIDL names a live child of the Shell folder. StrRetToStrW consumes STRRET.
    let mut name = STRRET::default();
    folder.GetDisplayNameOf(pidl, SHGDN_NORMAL, &mut name).ok()?;
    let mut ptr = PWSTR::null();
    StrRetToStrW(&mut name, Some(pidl), &mut ptr).ok()?;
    shell_string(ptr)
}
