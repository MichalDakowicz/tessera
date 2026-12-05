//! Anti-aliased rounded rectangles through GDI+. A `Round` holds one graphics object, path and
//! brush for a DC and reuses them for every fill until it is dropped, so a paint pass that fills
//! several rounded shapes allocates them once.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::Graphics::GdiPlus::*;

use super::{argb, started};

/// GDI+ drawing state for one DC. Create it after the target bitmap is selected into the DC and
/// drop it before another bitmap is selected or the DC is freed. Drop it before drawing GDI on
/// top of its fills: deleting the graphics is what guarantees they are on the DC.
pub struct Round {
    g: *mut GpGraphics,
    path: *mut GpPath,
    brush: *mut GpSolidFill,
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
        let mut r = Round { g: std::ptr::null_mut(), path: std::ptr::null_mut(), brush: std::ptr::null_mut() };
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
            let mut pen: *mut GpPen = std::ptr::null_mut();
            if GdipCreatePen1(argb(b), 1.0, UnitPixel, &mut pen) == Status(0) {
                GdipDrawPath(self.g, pen, path);
                GdipDeletePen(pen);
            }
        }
        // GDI text and icons drawn next must land on top of this fill.
        GdipFlush(self.g, FlushIntentionFlush);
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
        GdipFlush(self.g, FlushIntentionFlush);
    }
}

impl Drop for Round {
    fn drop(&mut self) {
        // SAFETY: each pointer is null or an object this value made and nothing else frees.
        unsafe {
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
