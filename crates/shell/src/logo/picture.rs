//! A picture file scaled into a premultiplied DIB and clipped to an anti-aliased circle: the
//! account picture in the Start footer. Loaded once per Start open, kept selected into its own
//! memory DC so each paint is one `AlphaBlend`, and dropped on close.

use std::ffi::c_void;

use windows::Win32::Graphics::Gdi::{
    AlphaBlend, CreateCompatibleDC, DeleteDC, GetObjectW, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAP,
    BLENDFUNCTION, HDC, HGDIOBJ,
};
use windows::Win32::Graphics::GdiPlus::{GdipCreateBitmapFromStream, GpBitmap, Status};
use windows::Win32::UI::Shell::SHCreateMemStream;

use super::{scale, started, Img};

/// An image ready to blit: its DIB stays selected into a memory DC of its own from load to
/// drop, so painting creates no GDI objects.
pub struct Ready {
    dc: HDC,
    old: HGDIOBJ,
    img: Img,
}

impl Ready {
    /// Select `img` into a new memory DC. `None` (and `img` freed) when no DC can be made.
    ///
    /// # Safety
    ///
    /// `img.bmp` must be a live DIB that is not selected into any other DC.
    unsafe fn new(img: Img) -> Option<Ready> {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let old = SelectObject(dc, img.bmp.into());
        Some(Ready { dc, old, img })
    }

    /// Blend the image onto `hdc` with its top-left corner at `x`, `y`.
    ///
    /// # Safety
    ///
    /// `hdc` must be a live GDI device context.
    pub unsafe fn draw(&self, hdc: HDC, x: i32, y: i32) {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let px = self.img.px;
        let _ = AlphaBlend(hdc, x, y, px, px, self.dc, 0, 0, px, px, blend);
    }
}

impl Drop for Ready {
    fn drop(&mut self) {
        // SAFETY: `dc` is owned by this `Ready` and deleted once, after the DIB is deselected so
        // `img` can delete it when it drops next.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteDC(self.dc);
        }
    }
}

/// The image file read into `bytes` (any format GDI+ reads: JPEG, PNG, BMP) scaled to `px`
/// square, clipped to a circle and made ready to blit. `None` when GDI+ is not started or the
/// bytes do not decode. Decoding from memory opens no file, so this cannot block on a share.
///
/// # Safety
///
/// GDI+ must be started on this thread.
pub unsafe fn circle_from_bytes(bytes: &[u8], px: i32) -> Option<Ready> {
    if !started() || px <= 0 || bytes.is_empty() {
        return None;
    }
    // The stream holds its own copy of `bytes`.
    let stream = SHCreateMemStream(Some(bytes))?;
    let mut src: *mut GpBitmap = std::ptr::null_mut();
    if GdipCreateBitmapFromStream(&stream, &mut src) != Status(0) || src.is_null() {
        return None;
    }
    // GDI+ reads the stream lazily, so scale (which disposes `src`) before it is released.
    let img = scale(src, px)?;
    drop(stream);
    let mut bm = BITMAP::default();
    let got = GetObjectW(img.bmp.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut c_void));
    if got == 0 || bm.bmBits.is_null() {
        return None;
    }
    // SAFETY: `img.bmp` is the `px` by `px` 32-bit top-down DIB section `scale` made; its bits
    // are `px * px * 4` bytes, owned by `img` and not used by GDI while this runs.
    let bits = std::slice::from_raw_parts_mut(bm.bmBits as *mut u8, (px * px * 4) as usize);
    clip_circle(bits, px);
    Ready::new(img)
}

/// How much of pixel (`x`, `y`) lies inside the circle inscribed in a `px` square, 0 to 255:
/// one pixel of anti-aliasing across the edge.
fn coverage(x: i32, y: i32, px: i32) -> u32 {
    let r = px as f32 / 2.0;
    let (dx, dy) = (x as f32 + 0.5 - r, y as f32 + 0.5 - r);
    let inside = r - (dx * dx + dy * dy).sqrt() + 0.5;
    (inside.clamp(0.0, 1.0) * 255.0).round() as u32
}

/// Scale every premultiplied BGRA pixel of a `px` square by its circle coverage, so the corners
/// become transparent and the edge is smooth.
fn clip_circle(bits: &mut [u8], px: i32) {
    for (i, p) in bits.as_chunks_mut::<4>().0.iter_mut().enumerate().take((px * px) as usize) {
        let cov = coverage(i as i32 % px, i as i32 / px, px);
        if cov < 255 {
            for ch in p.iter_mut() {
                *ch = ((u32::from(*ch) * cov + 127) / 255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centre_is_opaque_corners_are_clear_and_edge_is_partial() {
        assert_eq!(coverage(16, 16, 32), 255);
        assert_eq!(coverage(0, 0, 32), 0);
        assert_eq!(coverage(31, 31, 32), 0);
        // On the circle's left edge, middle row: partly covered.
        let edge = coverage(0, 16, 32);
        assert!(edge > 0 && edge < 255, "{edge}");
    }

    #[test]
    fn coverage_is_symmetric() {
        for (x, y) in [(0, 10), (3, 4), (7, 1), (12, 0)] {
            let c = coverage(x, y, 40);
            assert_eq!(c, coverage(39 - x, y, 40));
            assert_eq!(c, coverage(x, 39 - y, 40));
            assert_eq!(c, coverage(y, x, 40));
        }
    }

    #[test]
    fn clipping_clears_corners_and_keeps_the_centre() {
        let px = 8;
        let mut bits = vec![200u8; (px * px * 4) as usize];
        clip_circle(&mut bits, px);
        assert_eq!(&bits[..4], &[0, 0, 0, 0]);
        let mid = ((4 * px + 4) * 4) as usize;
        assert_eq!(&bits[mid..mid + 4], &[200, 200, 200, 200]);
        // Premultiplied stays valid: no channel above its alpha.
        for p in bits.as_chunks::<4>().0 {
            assert!(p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]);
        }
    }
}
