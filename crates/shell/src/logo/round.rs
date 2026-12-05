//! Anti-aliased rounded rectangles through GDI+. A `Round` holds one graphics object, path,
//! brush and border pen for a DC and reuses them for every fill until it is dropped, so a paint
//! pass that fills several rounded shapes makes them once.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::Graphics::GdiPlus::*;

use super::{argb, started};

/// GDI+ drawing state for one DC. Create it after the target bitmap is selected into the DC and
/// drop it before another bitmap is selected or the DC is freed. Every fill flushes before it
/// returns, so GDI drawn after it lands on top while the graphics is still live.
pub struct Round {
    g: *mut GpGraphics,
    path: *mut GpPath,
    brush: *mut GpSolidFill,
    /// The 1 px border pen, made on the first bordered fill.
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
        let mut r = Round { g: null_mut(), path: null_mut(), brush: null_mut(), pen: null_mut() };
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

    /// Fill `r` (0x00BBGGRR) with corners of `radius`, with an optional 1 px border drawn
    /// inside the same outline.
    ///
    /// # Safety
    ///
    /// GDI+ and the DC passed to `Round::new` must still be live, with the target bitmap selected.
    pub unsafe fn fill(&mut self, r: &RECT, rgb: u32, border: Option<u32>, radius: i32) {
        let path = self.path;
        GdipResetPath(path);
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
        GdipSetSolidFillColor(self.brush, argb(rgb));
        GdipFillPath(self.g, self.brush as *mut GpBrush, path);
        if let Some(b) = border {
            if self.pen.is_null() {
                made(1);
                if GdipCreatePen1(argb(b), 1.0, UnitPixel, &mut self.pen) != Status(0) {
                    self.pen = std::ptr::null_mut();
                }
            }
            if !self.pen.is_null() {
                GdipSetPenColor(self.pen, argb(b));
                GdipDrawPath(self.g, self.pen, path);
            }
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
        let path = self.path;
        GdipResetPath(path);
        let (x, y) = (r.left as f32, r.top as f32);
        let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        let d = ((radius * 2) as f32).min(w).min(h);
        if d <= 0.5 {
            GdipAddPathRectangle(path, x, y, w, h);
        } else {
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
        }
        GdipSetSolidFillColor(self.brush, argb(rgb));
        GdipFillPath(self.g, self.brush as *mut GpBrush, path);
        GdipFlush(self.g, FlushIntentionSync);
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
