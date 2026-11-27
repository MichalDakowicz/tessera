//! Read an HICON's pixels with their alpha intact.
//!
//! GDI+ `GdipCreateBitmapFromHICON` drops the alpha channel of 32-bit icons and fills the
//! transparent area black, so Start tiles drew on black squares. Here the colour and mask
//! bitmaps are read straight, and the alpha is taken from the colour bitmap when it has one
//! and from the AND mask otherwise (older 24-bit and paletted icons).

use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, HICON, ICONINFO};

/// Top-down straight-alpha BGRA pixels of `icon` with its width and height, or None for a
/// monochrome icon (no colour bitmap) or a failed read.
pub(crate) unsafe fn pixels(icon: HICON) -> Option<(Vec<u8>, i32, i32)> {
    let mut info = ICONINFO::default();
    GetIconInfo(icon, &mut info).ok()?;
    // SAFETY: GetIconInfo hands us copies of both bitmaps; they are deleted below.
    let out = read(info.hbmColor, info.hbmMask);
    if !info.hbmColor.is_invalid() {
        let _ = DeleteObject(info.hbmColor.into());
    }
    if !info.hbmMask.is_invalid() {
        let _ = DeleteObject(info.hbmMask.into());
    }
    out
}

unsafe fn read(color: HBITMAP, mask: HBITMAP) -> Option<(Vec<u8>, i32, i32)> {
    if color.is_invalid() {
        return None;
    }
    let mut bm = BITMAP::default();
    if GetObjectW(color.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut BITMAP as *mut _)) == 0 {
        return None;
    }
    let (w, h) = (bm.bmWidth, bm.bmHeight);
    if w <= 0 || h <= 0 || w > 1024 || h > 1024 {
        return None;
    }
    let mut bits = bgra(color, w, h)?;
    let mask_bits = if mask.is_invalid() { None } else { bgra(mask, w, h) };
    fix_alpha(&mut bits, mask_bits.as_deref());
    Some((bits, w, h))
}

/// The bitmap as top-down 32-bit BGRA, converted by GDI from whatever depth it has.
unsafe fn bgra(bmp: HBITMAP, w: i32, h: i32) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let screen = GetDC(None);
    let rows = GetDIBits(screen, bmp, 0, h as u32, Some(buf.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
    ReleaseDC(None, screen);
    (rows == h).then_some(buf)
}

/// Give `bits` a straight alpha channel. A colour bitmap with any non-zero alpha already has
/// one. Otherwise each pixel is opaque where the AND mask is black and clear where it is set
/// (the mask read as BGRA is 0x000000 or 0xFFFFFF); with no mask, fully opaque.
pub(crate) fn fix_alpha(bits: &mut [u8], mask: Option<&[u8]>) {
    if bits.as_chunks::<4>().0.iter().any(|p| p[3] != 0) {
        return;
    }
    for (i, p) in bits.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let clear = mask.and_then(|m| m.get(i * 4)).is_some_and(|&b| b != 0);
        p[3] = if clear { 0 } else { 255 };
    }
}

#[cfg(test)]
mod tests {
    use super::fix_alpha;

    #[test]
    fn keeps_existing_alpha() {
        let mut px = vec![10, 20, 30, 0, 10, 20, 30, 128];
        fix_alpha(&mut px, Some(&[0, 0, 0, 0, 255, 255, 255, 0]));
        assert_eq!(px, vec![10, 20, 30, 0, 10, 20, 30, 128]);
    }

    #[test]
    fn alpha_from_mask_when_colour_has_none() {
        let mut px = vec![1, 2, 3, 0, 4, 5, 6, 0];
        fix_alpha(&mut px, Some(&[0, 0, 0, 0, 255, 255, 255, 0]));
        assert_eq!(px, vec![1, 2, 3, 255, 4, 5, 6, 0]);
    }

    #[test]
    fn opaque_without_mask() {
        let mut px = vec![1, 2, 3, 0];
        fix_alpha(&mut px, None);
        assert_eq!(px[3], 255);
    }
}
