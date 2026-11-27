//! Image drawing for the taskbar: the Windows logo from the bundled PNG,
//! smoothly scaled icons, and anti-aliased rounded rectangles, all through GDI+.
//!
//! GDI+ stays loaded for the life of the process. Every image is scaled once
//! into a premultiplied 32-bit DIB at the size it is drawn, so painting is a
//! single `AlphaBlend`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::HICON;

/// GDI+ PixelFormat32bppPARGB.
const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;

/// The Windows 11 logo, 96 px square (7.6 KB), with its per-pane gradients.
const LOGO_PNG: &[u8] = include_bytes!("../assets/windows-11.png");

/// A premultiplied 32-bit bitmap, deleted when dropped.
pub struct Img {
    pub bmp: HBITMAP,
    pub px: i32,
}

pub type Logo = Img;

impl Drop for Img {
    fn drop(&mut self) {
        // SAFETY: `self.bmp` is a DIB section owned exclusively by this `Img` and deleted once.
        unsafe {
            let _ = DeleteObject(self.bmp.into());
        }
    }
}

static TOKEN: AtomicUsize = AtomicUsize::new(0);

/// Start GDI+ for the life of the process. It is what makes icons and rounded
/// corners smooth; the cost is a few MB, measured in PERF.md.
///
/// # Safety
///
/// Must be called once on the UI thread before any other `logo` function, paired with `shutdown`.
pub unsafe fn startup() {
    let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    let mut token = 0usize;
    if GdiplusStartup(&mut token, &input, std::ptr::null_mut()) == Status(0) {
        TOKEN.store(token, Ordering::Relaxed);
    }
}

/// # Safety
///
/// Must be called once at exit after all `Img` values and GDI+ bitmaps have been dropped.
pub unsafe fn shutdown() {
    let t = TOKEN.swap(0, Ordering::Relaxed);
    if t != 0 {
        GdiplusShutdown(t);
    }
}

fn started() -> bool {
    TOKEN.load(Ordering::Relaxed) != 0
}

/// Premultiplied top-down 32-bit DIB that GDI+ can draw straight into.
///
/// # Safety
///
/// Creates an owned top-down 32-bit DIB section of `px` by `px` pixels; caller owns the `HBITMAP`.
unsafe fn dib(px: i32) -> Option<(HBITMAP, *mut c_void)> {
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: px,
            biHeight: -px,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let bmp = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
    Some((bmp, bits))
}

/// Scale a GDI+ bitmap to `px` by `px` with bicubic filtering. Takes ownership
/// of `src` and disposes it.
///
/// # Safety
///
/// GDI+ must be started and `src` must be a valid non-null `GpBitmap` owned by the caller.
unsafe fn scale(src: *mut GpBitmap, px: i32) -> Option<Img> {
    let Some((bmp, bits)) = dib(px) else {
        GdipDisposeImage(src as *mut GpImage);
        return None;
    };
    let mut dst: *mut GpBitmap = std::ptr::null_mut();
    let mut g: *mut GpGraphics = std::ptr::null_mut();
    let ok = GdipCreateBitmapFromScan0(px, px, px * 4, PIXEL_FORMAT_32BPP_PARGB, Some(bits as *const u8), &mut dst)
        == Status(0)
        && GdipGetImageGraphicsContext(dst as *mut GpImage, &mut g) == Status(0)
        && GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic) == Status(0)
        && GdipSetPixelOffsetMode(g, PixelOffsetModeHalf) == Status(0)
        && GdipDrawImageRectI(g, src as *mut GpImage, 0, 0, px, px) == Status(0);
    if !g.is_null() {
        GdipDeleteGraphics(g);
    }
    if !dst.is_null() {
        GdipDisposeImage(dst as *mut GpImage);
    }
    GdipDisposeImage(src as *mut GpImage);
    if ok {
        Some(Img { bmp, px })
    } else {
        let _ = DeleteObject(bmp.into());
        None
    }
}

/// The Windows logo scaled to `px`. `None` if GDI+ is unavailable.
///
/// # Safety
///
/// GDI+ must be started; `LOGO_PNG` is static for the stream lifetime until `scale` finishes.
pub unsafe fn render(px: i32) -> Option<Logo> {
    if !started() {
        return None;
    }
    let stream = SHCreateMemStream(Some(LOGO_PNG))?;
    let mut src: *mut GpBitmap = std::ptr::null_mut();
    if GdipCreateBitmapFromStream(&stream, &mut src) != Status(0) || src.is_null() {
        return None;
    }
    // GDI+ reads the stream lazily, so scale before the stream is released.
    scale(src, px)
}

/// Scale an icon to `px` with bicubic filtering into a premultiplied bitmap. The pixels are
/// read with their alpha (see `hicon`); GDI+'s own HICON import is only the fallback for
/// monochrome icons, because it fills a 32-bit icon's transparent area black.
///
/// # Safety
///
/// GDI+ must be started and `icon` must be a live `HICON` (or invalid, which returns `None`).
unsafe fn from_hicon(icon: HICON, px: i32) -> Option<Img> {
    if !started() || icon.is_invalid() {
        return None;
    }
    if let Some((bits, w, h)) = super::hicon::pixels(icon) {
        return from_argb(&bits, w, h, px);
    }
    let mut src: *mut GpBitmap = std::ptr::null_mut();
    if GdipCreateBitmapFromHICON(icon, &mut src) != Status(0) || src.is_null() {
        return None;
    }
    scale(src, px)
}

thread_local! {
    static CACHE: RefCell<HashMap<(isize, i32), Img>> = RefCell::new(HashMap::new());
}

/// Drop every cached scaled icon. Call when icon handles may have changed.
pub fn clear_cache() {
    // A fresh map, so its table is freed too and not only its images.
    CACHE.with(|c| *c.borrow_mut() = HashMap::new());
}

/// Draw `icon` at `px` by `px` with its top-left at `x`, `y`, scaling it once
/// and reusing the result. Returns false if it could not be drawn.
///
/// # Safety
///
/// GDI+ must be started, `hdc` a live GDI device context, and `icon` a live `HICON` until `clear_cache`.
pub unsafe fn draw_hicon(hdc: HDC, icon: HICON, x: i32, y: i32, px: i32) -> bool {
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 160 {
            c.clear();
        }
        let key = (icon.0 as isize, px);
        if let std::collections::hash_map::Entry::Vacant(e) = c.entry(key) {
            match from_hicon(icon, px) {
                Some(img) => {
                    e.insert(img);
                }
                None => return false,
            }
        }
        draw(hdc, &c[&key], x, y);
        true
    })
}

/// COLORREF is 0x00BBGGRR; GDI+ wants 0xAARRGGBB.
fn argb(rgb: u32) -> u32 {
    0xFF00_0000 | ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF)
}

/// Fill an anti-aliased rounded rectangle, with an optional 1 px border drawn
/// inside the same outline.
///
/// # Safety
///
/// GDI+ must be started and `hdc` must be a live GDI device context.
pub unsafe fn fill_round(hdc: HDC, r: &RECT, rgb: u32, border: Option<u32>, radius: i32) {
    if !started() {
        return;
    }
    let mut g: *mut GpGraphics = std::ptr::null_mut();
    if GdipCreateFromHDC(hdc, &mut g) != Status(0) {
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let mut path: *mut GpPath = std::ptr::null_mut();
    let mut brush: *mut GpSolidFill = std::ptr::null_mut();
    if GdipCreatePath(FillModeWinding, &mut path) == Status(0)
        && GdipCreateSolidFill(argb(rgb), &mut brush) == Status(0)
    {
        // Inset by half a pixel so the 1 px border stays inside `r`.
        let (x, y) = (r.left as f32 + 0.5, r.top as f32 + 0.5);
        let (w, h) = ((r.right - r.left) as f32 - 1.0, (r.bottom - r.top) as f32 - 1.0);
        let d = (radius * 2).min(r.right - r.left).min(r.bottom - r.top) as f32;
        if d <= 0.5 {
            GdipAddPathRectangle(path, x, y, w, h);
        } else {
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
        }
        GdipFillPath(g, brush as *mut GpBrush, path);
        if let Some(b) = border {
            let mut pen: *mut GpPen = std::ptr::null_mut();
            if GdipCreatePen1(argb(b), 1.0, UnitPixel, &mut pen) == Status(0) {
                GdipDrawPath(g, pen, path);
                GdipDeletePen(pen);
            }
        }
    }
    if !brush.is_null() {
        GdipDeleteBrush(brush as *mut GpBrush);
    }
    if !path.is_null() {
        GdipDeletePath(path);
    }
    GdipDeleteGraphics(g);
}

/// Draw an image with its top-left corner at `x`, `y`.
///
/// # Safety
///
/// `hdc` must be a live GDI device context and `img.bmp` a valid premultiplied 32-bit DIB owned by `img`.
pub unsafe fn draw(hdc: HDC, img: &Img, x: i32, y: i32) {
    let src = CreateCompatibleDC(Some(hdc));
    let old = SelectObject(src, img.bmp.into());
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let _ = AlphaBlend(hdc, x, y, img.px, img.px, src, 0, 0, img.px, img.px, blend);
    SelectObject(src, old);
    let _ = DeleteDC(src);
}

/// Resample `img` to `px` by `px` with bicubic filtering into a new bitmap, or None if it is
/// already that size or GDI+ is unavailable. `img.bmp` is a DIB section, so its pixels are read
/// in place.
///
/// # Safety
///
/// GDI+ must be started and `img.bmp` must be a live `img.px`-sized premultiplied 32-bit DIB section.
pub unsafe fn rescale(img: &Img, px: i32) -> Option<Img> {
    if img.px == px || !started() {
        return None;
    }
    let mut bm = BITMAP::default();
    let got = GetObjectW(img.bmp.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut c_void));
    if got == 0 || bm.bmBits.is_null() {
        return None;
    }
    let mut src: *mut GpBitmap = std::ptr::null_mut();
    if GdipCreateBitmapFromScan0(
        img.px,
        img.px,
        img.px * 4,
        PIXEL_FORMAT_32BPP_PARGB,
        Some(bm.bmBits as *const u8),
        &mut src,
    ) != Status(0)
        || src.is_null()
    {
        return None;
    }
    scale(src, px)
}

/// GDI+ PixelFormat32bppARGB (straight, not premultiplied, alpha).
const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;

/// Scale top-down straight-alpha BGRA pixels of `w` by `h` down to `px`.
///
/// # Safety
///
/// GDI+ must be started; `w` and `h` must be positive with `w * 4` and `w * h * 4` fitting in `i32`, and `bits` must cover `w * h * 4` bytes (the runtime check alone can overflow `i32` for arbitrary sizes) and stay borrowed while `src` is scaled.
pub unsafe fn from_argb(bits: &[u8], w: i32, h: i32, px: i32) -> Option<Img> {
    if !started() || bits.len() < (w * h * 4) as usize {
        return None;
    }
    let mut src: *mut GpBitmap = std::ptr::null_mut();
    if GdipCreateBitmapFromScan0(w, h, w * 4, PIXEL_FORMAT_32BPP_ARGB, Some(bits.as_ptr()), &mut src) != Status(0)
        || src.is_null()
    {
        return None;
    }
    scale(src, px)
}
