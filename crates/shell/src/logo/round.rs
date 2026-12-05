//! Anti-aliased rounded rectangles through GDI+. A `Round` holds one graphics object, path,
//! brush and border pen for a DC and reuses them for every fill until it is dropped, so a paint
//! pass that fills several rounded shapes makes them once.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::Graphics::GdiPlus::*;

use super::{argb, started};

/// GDI+ drawing state for one DC. Create it after the target bitmap is selected into the DC and
/// drop it before another bitmap is selected or the DC is freed. Every fill flushes before it
/// returns; GDI drawn on the DC while the graphics is live goes through `gdi`.
pub struct Round {
    /// The DC the graphics was made for.
    target: HDC,
    g: *mut GpGraphics,
    path: *mut GpPath,
    brush: *mut GpSolidFill,
    /// The stroke pen, made on the first border or ring.
    pen: *mut GpPen,
}

/// GDI+ objects made by `Round`, counted for the paint benchmark.
#[cfg(test)]
pub(crate) static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn made(n: usize) {
    #[cfg(test)]
    MADE.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
    let _ = n;
}

impl Round {
    /// None when GDI+ is not running or any of its objects could not be made.
    ///
    /// # Safety
    ///
    /// `hdc` must be a live DC. It and its selected bitmap must remain valid until this value is dropped.
    pub unsafe fn new(hdc: HDC) -> Option<Round> {
        if !started() {
            return None;
        }
        use std::ptr::null_mut;
        let mut r = Round { target: hdc, g: null_mut(), path: null_mut(), brush: null_mut(), pen: null_mut() };
        made(3);
        // `Drop` frees whichever objects were made if a later one fails.
        if GdipCreateFromHDC(hdc, &mut r.g) != Status(0)
            || GdipCreatePath(FillModeWinding, &mut r.path) != Status(0)
            || GdipCreateSolidFill(0, &mut r.brush) != Status(0)
        {
            return None;
        }
        GdipSetSmoothingMode(r.g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(r.g, PixelOffsetModeHalf);
        Some(r)
    }

    /// Make the rounded outline of `r` in the path, inset by `inset` px on every side.
    unsafe fn shape(&mut self, r: &RECT, radius: i32, inset: f32) {
        let path = self.path;
        GdipResetPath(path);
        let (x, y) = (r.left as f32 + inset, r.top as f32 + inset);
        let (w, h) = ((r.right - r.left) as f32 - 2.0 * inset, (r.bottom - r.top) as f32 - 2.0 * inset);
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
    }

    /// Stroke the current path with a pen of `width` px, if one could be made. The pen is made
    /// once and recoloured and resized for each stroke.
    unsafe fn stroke(&mut self, rgb: u32, width: f32) {
        if self.pen.is_null() {
            made(1);
            if GdipCreatePen1(argb(rgb), width, UnitPixel, &mut self.pen) != Status(0) {
                self.pen = std::ptr::null_mut();
                return;
            }
        }
        GdipSetPenColor(self.pen, argb(rgb));
        GdipSetPenWidth(self.pen, width);
        GdipDrawPath(self.g, self.pen, self.path);
    }

    /// Fill `r` (0x00BBGGRR) with corners of `radius`, with an optional 1 px border drawn
    /// inside the same outline.
    ///
    /// # Safety
    ///
    /// GDI+ and the DC passed to `Round::new` must still be live, with the target bitmap selected.
    pub unsafe fn fill(&mut self, r: &RECT, rgb: u32, border: Option<u32>, radius: i32) {
        // Inset by half a pixel so the 1 px border stays inside `r`.
        self.shape(r, radius, 0.5);
        GdipSetSolidFillColor(self.brush, argb(rgb));
        GdipFillPath(self.g, self.brush as *mut GpBrush, self.path);
        if let Some(b) = border {
            self.stroke(b, 1.0);
        }
        // GDI text and icons drawn next must land on top of this fill.
        GdipFlush(self.g, FlushIntentionSync);
    }
}

impl Round {
    /// Fill `r` (0x00BBGGRR) edge to edge, with no half-pixel inset: a small shape such as a
    /// 3 px pill then covers whole pixel rows instead of fading its first and last.
    ///
    /// # Safety
    ///
    /// GDI+ and the DC passed to `Round::new` must still be live, with the target bitmap selected.
    pub unsafe fn fill_exact(&mut self, r: &RECT, rgb: u32, radius: i32) {
        self.shape(r, radius, 0.0);
        GdipSetSolidFillColor(self.brush, argb(rgb));
        GdipFillPath(self.g, self.brush as *mut GpBrush, self.path);
        GdipFlush(self.g, FlushIntentionSync);
    }

    /// Stroke only the outline of `r` (0x00BBGGRR), `width` px wide inside it, with outer corners
    /// of `radius`; what is inside the ring is left as it is.
    ///
    /// # Safety
    ///
    /// GDI+ and the DC passed to `Round::new` must still be live, with the target bitmap selected.
    pub unsafe fn ring(&mut self, r: &RECT, rgb: u32, width: i32, radius: i32) {
        // The pen is centred on the path, so the path runs half a width in from `r`.
        self.shape(r, radius - width / 2, width as f32 / 2.0);
        self.stroke(rgb, width as f32);
        GdipFlush(self.g, FlushIntentionSync);
    }
}

impl Round {
    /// Run GDI drawing `f` on the DC this graphics draws to, lent by `GdipGetDC`: GDI+ work
    /// queued so far lands first, and no GDI+ call runs on the graphics until `f` returns. GDI
    /// must not draw on that DC any other way while the graphics is live (KB 311221).
    ///
    /// # Safety
    ///
    /// GDI+ and the DC passed to `Round::new` must still be live, with the target bitmap selected.
    /// `f` may draw on the DC it is given and restore what it selects, but not keep it or free it.
    pub unsafe fn gdi<R>(&mut self, f: impl FnOnce(HDC) -> R) -> R {
        let mut dc = HDC::default();
        if GdipGetDC(self.g, &mut dc) != Status(0) || dc.is_invalid() {
            // The graphics could not lend its DC; it only drew through `fill`, which flushed.
            return f(self.target);
        }
        let out = f(dc);
        GdipReleaseDC(self.g, dc);
        out
    }
}

impl Drop for Round {
    fn drop(&mut self) {
        // SAFETY: each pointer is null or an object this value made and nothing else frees.
        unsafe {
            if !self.pen.is_null() {
                GdipDeletePen(self.pen);
            }
            if !self.brush.is_null() {
                GdipDeleteBrush(self.brush as *mut GpBrush);
            }
            if !self.path.is_null() {
                GdipDeletePath(self.path);
            }
            if !self.g.is_null() {
                GdipDeleteGraphics(self.g);
            }
        }
    }
}
