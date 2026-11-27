//! The Windows app theme, read once at start so colour pickers seed from the right palette.

use std::ffi::c_void;

use windows::core::w;
use windows::Win32::System::Registry::*;

/// Dark unless `SystemUsesLightTheme` is a non-zero DWORD. A missing value means dark.
pub fn dark_from_value(uses_light: Option<u32>) -> bool {
    uses_light.is_none_or(|v| v == 0)
}

/// Whether Windows is using the dark system theme.
pub fn system_dark() -> bool {
    dark_from_value(read_uses_light())
}

fn read_uses_light() -> Option<u32> {
    let mut data = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: static key and value names; `data` is a valid, writable u32 and `size` is its byte length.
    let err = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut data as *mut u32).cast::<c_void>()),
            Some(&mut size),
        )
    };
    err.is_ok().then_some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_maps_to_dark() {
        assert!(dark_from_value(None));
        assert!(dark_from_value(Some(0)));
        assert!(!dark_from_value(Some(1)));
    }
}
