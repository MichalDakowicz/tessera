//! Frame buffers. The default is today's opaque double buffer. When opacity, a backdrop or a
//! floating bar is on, the frame is drawn with plain GDI into a cached 32-bit DIB and then
//! given per-pixel alpha in one pass, so text and icons stay GDI-crisp and fully opaque while
//! the background is translucent. The DIB is presented with a BitBlt into a window whose frame
//! is extended into the client area (see `material.rs`), which makes DWM honour that alpha.

use super::*;
use windows::Win32::Graphics::Gdi::GdiFlush;

/// What the alpha pass needs to know. Colours are 0xRRGGBB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Spec {
    /// Background colour: pixels of exactly this colour get `bg_a`, everything else is opaque.
    pub bg: u32,
    pub bg_a: u8,
    /// 1 px outline colour, used only with `round`.
    pub border: u32,
    /// Rounded, outlined, transparent-outside shape (a floating bar) with this radius in px.
    pub round: Option<i32>,
}

#[derive(Clone, Copy)]
pub(crate) enum Slot {
    Bar = 0,
    Popup = 1,
    Start = 2,
}

struct Surf {
    bmp: HBITMAP,
    bits: *mut c_void,
    w: i32,
    h: i32,
}

thread_local! {
    static SURFS: RefCell<[Option<Surf>; 3]> = const { RefCell::new([None, None, None]) };
}

/// Free the cached DIB of `slot` (window closed, or the path went back to opaque).
pub(crate) fn release(slot: Slot) {
    let old = SURFS.with(|s| s.borrow_mut()[slot as usize].take());
    if let Some(o) = old {
        unsafe {
            let _ = DeleteObject(o.bmp.into());
        }
    }
}

/// The DIB for `slot` at `w` by `h`, made again only when the size changed.
unsafe fn surf(slot: Slot, w: i32, h: i32) -> Option<(HBITMAP, *mut c_void)> {
    if let Some(r) =
        SURFS.with(|s| s.borrow()[slot as usize].as_ref().filter(|x| x.w == w && x.h == h).map(|x| (x.bmp, x.bits)))
    {
        return Some(r);
    }
    release(slot);
    let bmi = BITMAPINFO {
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
    let mut bits: *mut c_void = std::ptr::null_mut();
    let bmp = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
    if bits.is_null() {
        let _ = DeleteObject(bmp.into());
        return None;
    }
    SURFS.with(|s| s.borrow_mut()[slot as usize] = Some(Surf { bmp, bits, w, h }));
    Some((bmp, bits))
}

/// A frame being drawn. `mem` is the DC to paint into.
pub(crate) struct Frame {
    pub mem: HDC,
    old: HGDIOBJ,
    /// The bitmap to delete at the end: only the opaque path owns one.
    owned: Option<HBITMAP>,
    spec: Option<Spec>,
    bits: *mut c_void,
    w: i32,
    h: i32,
}

/// Start a frame of `w` by `h` for the window DC `hdc`. `spec` None is the opaque path, with no
/// cached DIB kept; Some is the alpha path, falling back to opaque if the DIB cannot be made.
pub(crate) unsafe fn begin(slot: Slot, hdc: HDC, w: i32, h: i32, spec: Option<Spec>) -> Frame {
    let mem = CreateCompatibleDC(Some(hdc));
    let dib = match spec {
        Some(_) if w > 0 && h > 0 => surf(slot, w, h),
        _ => None,
    };
    let (bmp, owned, bits, spec) = match dib {
        Some((b, bits)) => (b, None, bits, spec),
        None => {
            release(slot);
            let b = CreateCompatibleBitmap(hdc, w, h);
            (b, Some(b), std::ptr::null_mut(), None)
        }
    };
    let old = SelectObject(mem, bmp.into());
    Frame { mem, old, owned, spec, bits, w, h }
}

/// Finish the frame: alpha pass if needed, copy to the window, free the per-paint objects.
pub(crate) unsafe fn end(f: Frame, hdc: HDC) {
    if let Some(spec) = &f.spec {
        // GDI batches drawing calls; the pixels must be complete before they are read here.
        let _ = GdiFlush();
        // SAFETY: `bits` points to the w*h 32-bit pixels of the DIB selected into `mem`, which
        // stays alive until `release`; nothing else touches it while this paint runs.
        let px = std::slice::from_raw_parts_mut(f.bits as *mut u32, (f.w * f.h) as usize);
        finish_pixels(px, f.w, f.h, spec);
    }
    let _ = BitBlt(hdc, 0, 0, f.w, f.h, Some(f.mem), 0, 0, SRCCOPY);
    SelectObject(f.mem, f.old);
    if let Some(b) = f.owned {
        let _ = DeleteObject(b.into());
    }
    let _ = DeleteDC(f.mem);
}

fn premul(p: u32) -> u32 {
    let a = p >> 24;
    if a == 255 {
        return p;
    }
    let ch = |s: u32| ((((p >> s) & 0xFF) * a + 127) / 255) << s;
    (a << 24) | ch(16) | ch(8) | ch(0)
}

/// Coverage (0..=1) and border weight (0..=1) of the pixel at (`x`, `y`) for a rounded
/// rectangle of `w` by `h` with corner radius `r`. Distance based, so edges are antialiased.
fn shape(w: i32, h: i32, r: i32, x: i32, y: i32) -> (f32, f32) {
    let (hw, hh, r) = (w as f32 / 2.0, h as f32 / 2.0, r as f32);
    let (qx, qy) = ((x as f32 + 0.5 - hw).abs() - (hw - r), (y as f32 + 0.5 - hh).abs() - (hh - r));
    let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
    let t = -d;
    ((t + 0.5).clamp(0.0, 1.0), (1.5 - t).clamp(0.0, 1.0))
}

fn lerp(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 0xFF) as f32, ((b >> s) & 0xFF) as f32);
        ((x + (y - x) * t).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

/// Turn a frame drawn opaque by GDI into premultiplied per-pixel alpha.
pub(crate) fn finish_pixels(px: &mut [u32], w: i32, h: i32, spec: &Spec) {
    let bg = spec.bg & 0xFF_FFFF;
    let bg_px = bg | (u32::from(spec.bg_a) << 24);
    for p in px.iter_mut() {
        *p = if *p & 0xFF_FFFF == bg { bg_px } else { *p | 0xFF00_0000 };
    }
    if let Some(r) = spec.round {
        let r = r.clamp(0, (w / 2).min(h / 2));
        let mut one = |x: i32, y: i32| {
            let (cov, bw) = shape(w, h, r, x, y);
            let p = &mut px[(y * w + x) as usize];
            let a = (*p >> 24) as f32;
            let rgb = lerp(*p & 0xFF_FFFF, spec.border, bw);
            let a = ((a + (255.0 - a) * bw) * cov).round() as u32;
            *p = (a << 24) | rgb;
        };
        for y in 0..h {
            if y < 2 || y >= h - 2 {
                (0..w).for_each(|x| one(x, y));
            } else {
                (0..(r + 2).min(w)).for_each(|x| one(x, y));
                ((w - r - 2).max(r + 2)..w).for_each(|x| one(x, y));
            }
        }
    }
    for p in px.iter_mut() {
        *p = premul(*p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(a: u8, round: Option<i32>) -> Spec {
        Spec { bg: 0x1C1C1C, bg_a: a, border: 0x363636, round }
    }

    #[test]
    fn background_gets_alpha_and_content_stays_opaque() {
        let mut px = vec![0x1C1C1C, 0xFFFFFF, 0x22D3EE, 0x1C1C1C];
        finish_pixels(&mut px, 4, 1, &spec(128, None));
        // 0x1C * 128 / 255 rounds to 0x0E.
        assert_eq!(px[0], 0x8000_0000 | 0x0E0E0E);
        assert_eq!(px[0], px[3]);
        assert_eq!(px[1], 0xFFFF_FFFF);
        assert_eq!(px[2], 0xFF22_D3EE);
    }

    #[test]
    fn full_and_zero_alpha() {
        let mut px = vec![0x1C1C1C];
        finish_pixels(&mut px, 1, 1, &spec(255, None));
        assert_eq!(px[0], 0xFF1C_1C1C);
        let mut px = vec![0x1C1C1C];
        finish_pixels(&mut px, 1, 1, &spec(0, None));
        assert_eq!(px[0], 0);
    }

    #[test]
    fn rounded_shape_is_clear_outside_and_outlined_inside() {
        let (w, h) = (40, 20);
        let mut px = vec![0x1C1C1C; (w * h) as usize];
        finish_pixels(&mut px, w, h, &spec(255, Some(8)));
        // The very corner is outside the curve.
        assert_eq!(px[0] >> 24, 0);
        // Mid top edge is the outline colour, fully opaque.
        assert_eq!(px[20], 0xFF36_3636);
        // Deep inside keeps the background.
        assert_eq!(px[(10 * w + 20) as usize], 0xFF1C_1C1C);
        // Left edge middle is outlined too.
        assert_eq!(px[(10 * w) as usize], 0xFF36_3636);
    }

    #[test]
    fn zero_radius_still_outlines() {
        let mut px = vec![0x1C1C1C; 100];
        finish_pixels(&mut px, 10, 10, &spec(255, Some(0)));
        assert_eq!(px[0], 0xFF36_3636);
        assert_eq!(px[55], 0xFF1C_1C1C);
    }
}
