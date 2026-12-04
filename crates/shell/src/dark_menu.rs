//! Dark/light mode for native Win32 popup menus (`TrackPopupMenuEx`).
//!
//! Windows 10 1903+ (build 18362) exposes `SetPreferredAppMode` (uxtheme ordinal 135) and
//! `FlushMenuThemes` (ordinal 136). `ForceDark` / `ForceLight` are used instead of `AllowDark`
//! because tessera's resolved theme can differ from the Windows theme. Both exports are loaded
//! once; older builds and missing exports fall back to default light menus without failing.

use std::cell::Cell;
use std::sync::OnceLock;
use windows::core::{s, w, PCSTR};
use windows::Win32::Foundation::FreeLibrary;
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;

/// Windows 10 1903, where ordinal 135 changed from `AllowDarkModeForApp(BOOL)` to
/// `SetPreferredAppMode(PreferredAppMode)`.
const MIN_BUILD: u32 = 18362;
const ORD_SET_PREFERRED_APP_MODE: usize = 135;
const ORD_FLUSH_MENU_THEMES: usize = 136;

/// `uxtheme.dll` `PreferredAppMode` values on Windows 10 1903+.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PreferredAppMode {
    ForceDark = 2,
    ForceLight = 3,
}

pub(crate) fn preferred_mode(is_dark: bool) -> PreferredAppMode {
    if is_dark {
        PreferredAppMode::ForceDark
    } else {
        PreferredAppMode::ForceLight
    }
}

fn supports_preferred_app_mode(major: u32, build: u32) -> bool {
    major > 10 || (major == 10 && build >= MIN_BUILD)
}

fn should_apply(last: Option<bool>, is_dark: bool) -> bool {
    last != Some(is_dark)
}

type SetPreferredAppModeFn = unsafe extern "system" fn(i32) -> i32;
type FlushMenuThemesFn = unsafe extern "system" fn();

struct Apis {
    set_preferred_app_mode: SetPreferredAppModeFn,
    flush_menu_themes: FlushMenuThemesFn,
}

static APIS: OnceLock<Option<Apis>> = OnceLock::new();

thread_local! {
    static LAST_DARK: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Apply the native popup-menu theme matching `is_dark` if it has not been applied yet or flipped.
///
/// # Safety
///
/// Must be called on the UI thread with no `STATE` borrow held.
pub(crate) unsafe fn sync(is_dark: bool) {
    let changed = LAST_DARK.with(|last| {
        if should_apply(last.get(), is_dark) {
            last.set(Some(is_dark));
            true
        } else {
            false
        }
    });
    if !changed {
        return;
    }
    let Some(apis) = APIS.get_or_init(|| load_apis()) else { return };
    // SAFETY: `apis` holds `uxtheme.dll` exports verified on build >= 18362 and kept loaded for
    // the process lifetime; `set_preferred_app_mode` takes the `i32` enum value (`2` or `3`).
    (apis.set_preferred_app_mode)(preferred_mode(is_dark) as i32);
    (apis.flush_menu_themes)();
}

/// Query the true Windows major and build numbers via `RtlGetVersion`.
///
/// # Safety
///
/// `ntdll.dll` is always mapped in user-mode Windows processes; `info` is a stack local with
/// `dwOSVersionInfoSize` set to its exact byte size.
unsafe fn os_version() -> Option<(u32, u32)> {
    type RtlGetVersionFn = unsafe extern "system" fn(*mut OSVERSIONINFOW) -> i32;
    let ntdll = GetModuleHandleW(w!("ntdll.dll")).ok()?;
    let f = GetProcAddress(ntdll, s!("RtlGetVersion"))?;
    // SAFETY: `RtlGetVersion` has signature `NTSTATUS NTAPI RtlGetVersion(PRTL_OSVERSIONINFOW)`
    // and `OSVERSIONINFOW` matches `RTL_OSVERSIONINFOW` layout.
    let f: RtlGetVersionFn = std::mem::transmute(f);
    let mut info =
        OSVERSIONINFOW { dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    (f(&mut info) == 0).then_some((info.dwMajorVersion, info.dwBuildNumber))
}

/// Load `SetPreferredAppMode` and `FlushMenuThemes` by ordinal once on supported builds.
///
/// # Safety
///
/// Loads `uxtheme.dll` from System32 and keeps its module handle alive for the process lifetime
/// when both ordinals resolve; frees it on fallback.
unsafe fn load_apis() -> Option<Apis> {
    let (major, build) = os_version()?;
    if !supports_preferred_app_mode(major, build) {
        return None;
    }
    let lib = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
    let set_ptr = GetProcAddress(lib, PCSTR(ORD_SET_PREFERRED_APP_MODE as *const u8));
    let flush_ptr = GetProcAddress(lib, PCSTR(ORD_FLUSH_MENU_THEMES as *const u8));
    let (Some(set_ptr), Some(flush_ptr)) = (set_ptr, flush_ptr) else {
        let _ = FreeLibrary(lib);
        return None;
    };
    type FarProc = unsafe extern "system" fn() -> isize;
    // SAFETY: on Windows 10 build >= 18362, uxtheme ordinal 135 is
    // `PreferredAppMode WINAPI SetPreferredAppMode(PreferredAppMode)` (32-bit int ABI) and
    // ordinal 136 is `void WINAPI FlushMenuThemes()`. `lib` is kept loaded for the process.
    Some(Apis {
        set_preferred_app_mode: std::mem::transmute::<FarProc, SetPreferredAppModeFn>(set_ptr),
        flush_menu_themes: std::mem::transmute::<FarProc, FlushMenuThemesFn>(flush_ptr),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_core::{palette, Theme, ThemeMode};

    #[test]
    fn preferred_mode_maps_palette_darkness() {
        assert_eq!(preferred_mode(true), PreferredAppMode::ForceDark);
        assert_eq!(preferred_mode(true) as i32, 2);
        assert_eq!(preferred_mode(false), PreferredAppMode::ForceLight);
        assert_eq!(preferred_mode(false) as i32, 3);

        let dark_pal = palette(&Theme { mode: ThemeMode::Dark, ..Default::default() }, false, None);
        let light_pal = palette(&Theme { mode: ThemeMode::Light, ..Default::default() }, true, None);
        let sys_dark = palette(&Theme { mode: ThemeMode::System, ..Default::default() }, true, None);
        let sys_light = palette(&Theme { mode: ThemeMode::System, ..Default::default() }, false, None);
        assert_eq!(preferred_mode(dark_pal.dark), PreferredAppMode::ForceDark);
        assert_eq!(preferred_mode(light_pal.dark), PreferredAppMode::ForceLight);
        assert_eq!(preferred_mode(sys_dark.dark), PreferredAppMode::ForceDark);
        assert_eq!(preferred_mode(sys_light.dark), PreferredAppMode::ForceLight);
    }

    #[test]
    fn supports_preferred_app_mode_requires_win10_1903() {
        assert!(!supports_preferred_app_mode(6, 3));
        assert!(!supports_preferred_app_mode(10, 17763));
        assert!(!supports_preferred_app_mode(10, 18361));
        assert!(supports_preferred_app_mode(10, 18362));
        assert!(supports_preferred_app_mode(10, 22631));
        assert!(supports_preferred_app_mode(11, 0));
    }

    #[test]
    fn should_apply_only_when_unset_or_flipped() {
        assert!(should_apply(None, true));
        assert!(should_apply(None, false));
        assert!(!should_apply(Some(true), true));
        assert!(should_apply(Some(true), false));
        assert!(!should_apply(Some(false), false));
        assert!(should_apply(Some(false), true));
    }
}
