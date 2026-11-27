//! A picture file scaled into a premultiplied DIB and clipped to an anti-aliased circle: the
//! account picture in the Start footer. Loaded once per Start open, dropped on close.

use std::ffi::c_void;

use windows::core::PCWSTR;
use windows::Win32::Graphics::Gdi::{GetObjectW, BITMAP};
use windows::Win32::Graphics::GdiPlus::{GdipCreateBitmapFromFile, GpBitmap, Status};

use super::{scale, started, Img};

/// The image file at `path` (any format GDI+ reads: JPEG, PNG, BMP) scaled to `px` square and
/// clipped to a circle. `None` when GDI+ is not started or the file cannot be read.
///
/// # Safety
///
/// GDI+ must be started on this thread and `path` must be a NUL-terminated wide string.
pub unsafe fn circle_from_file(path: PCWSTR, px: i32) -> Option<Img> {
    if !started() || px <= 0 {
        return None;
    }
    let mut src: *mut GpBitmap = std::ptr::null_mut();
    if GdipCreateBitmapFromFile(path, &mut src) != Status(0) || src.is_null() {
        return None;
    }
    // `scale` disposes `src`, which releases the file.
    let img = scale(src, px)?;
    let mut bm = BITMAP::default();
    let got = GetObjectW(img.bmp.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut c_void));
    if got == 0 || bm.bmBits.is_null() {
        return None;
    }
    // SAFETY: `img.bmp` is the `px` by `px` 32-bit top-down DIB section `scale` made; its bits
    // are `px * px * 4` bytes, owned by `img` and not used by GDI while this runs.
    let bits = std::slice::from_raw_parts_mut(bm.bmBits as *mut u8, (px * px * 4) as usize);
    clip_circle(bits, px);
    Some(img)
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
