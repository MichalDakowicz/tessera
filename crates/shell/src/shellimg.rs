//! App icons the way the Windows taskbar gets them: ask the shell for the
//! item's image at the exact size (it picks the best resource and the
//! packaged-app assets), instead of stretching the 16/32 px icon a window
//! hands out.

use std::path::Path;

use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, PROPERTYKEY, SIZE};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY};

use super::cfg::path_probe;
use super::logo::Img;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Image of a shell item (file, folder or AppsFolder entry) at `px` by `px`.
///
/// The shell is asked for twice the size and the result is scaled down with
/// bicubic filtering; its own scaler at exactly `px` is visibly rougher. The
/// shell bitmap has straight alpha, which GDI+ converts correctly.
///
/// # Safety
///
/// COM and GDI+ must be initialized on the calling thread; `GetDIBits` writes into a `bw * bh * 4`
/// byte buffer before `bmp` is deleted.
unsafe fn item_image(parsing_name: &str, px: i32) -> Option<Img> {
    let w = wide(parsing_name);
    let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None::<&IBindCtx>).ok()?;
    let factory: IShellItemImageFactory = item.cast().ok()?;
    let big = (px * 2).max(48);
    let bmp: HBITMAP = factory.GetImage(SIZE { cx: big, cy: big }, SIIGBF_ICONONLY).ok()?;
    let mut info = BITMAP::default();
    if GetObjectW(bmp.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut info as *mut BITMAP as *mut _)) == 0 {
        let _ = DeleteObject(bmp.into());
        return None;
    }
    let (bw, bh) = (info.bmWidth, info.bmHeight);
    let mut buf = vec![0u8; (bw * bh * 4) as usize];
    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: bw,
            biHeight: -bh,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let screen = GetDC(None);
    let rows = GetDIBits(screen, bmp, 0, bh as u32, Some(buf.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
    ReleaseDC(None, screen);
    let _ = DeleteObject(bmp.into());
    if rows == 0 {
        return None;
    }
    super::logo::from_argb(&buf, bw, bh, px)
}

/// Icon for a file or folder path.
///
/// # Safety
///
/// COM and GDI+ must be initialized on the calling thread.
pub unsafe fn from_path(path: &Path, px: i32) -> Option<Img> {
    if !path_probe::is_fixed(path) {
        return None;
    }
    item_image(&path.to_string_lossy(), px)
}

/// Icon for a packaged or registered app by its AppUserModelID.
///
/// # Safety
///
/// COM and GDI+ must be initialized on the calling thread.
pub unsafe fn from_aumid(aumid: &str, px: i32) -> Option<Img> {
    item_image(&format!(r"shell:AppsFolder\{aumid}"), px)
}

/// The window's explicit AppUserModelID, if it set one.
///
/// # Safety
///
/// COM must be initialized on the calling thread; `hwnd` may be any window handle, and `CoTaskMemFree`
/// frees `s` once.
pub unsafe fn window_aumid(hwnd: HWND) -> Option<String> {
    let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
    // PKEY_AppUserModel_ID
    let key = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 };
    let value = store.GetValue(&key).ok()?;
    let s: PWSTR = PropVariantToStringAlloc(&value).ok()?;
    let out = s.to_string().ok();
    CoTaskMemFree(Some(s.0 as *const _));
    out.filter(|s| !s.is_empty())
}

/// AppUserModelID of a packaged (MSIX/Store) app that owns `hwnd`'s process.
///
/// # Safety
///
/// `hwnd` may be any window handle; `buf` holds `len` = 130 `u16`s and `proc` is closed before return.
pub unsafe fn process_aumid(hwnd: HWND) -> Option<String> {
    use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut len = 130u32;
    let mut buf = [0u16; 130];
    let rc = GetApplicationUserModelId(proc, &mut len, Some(PWSTR(buf.as_mut_ptr())));
    let _ = windows::Win32::Foundation::CloseHandle(proc);
    (rc.0 == 0 && len > 1).then(|| String::from_utf16_lossy(&buf[..(len as usize - 1)]))
}
