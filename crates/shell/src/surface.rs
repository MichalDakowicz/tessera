//! Frame buffers. The default is today's opaque double buffer. When opacity, a backdrop or a
//! floating bar is on, the frame is drawn twice with plain GDI into a pair of cached 32-bit
//! DIBs, once over black and once over white, and `alpha.rs` recovers the real per-pixel alpha
//! from the two, so antialiased text and icon edges stay smooth over a translucent background.
//! The result is presented with a BitBlt into a window whose frame is extended into the client
//! area (see `material.rs`), which makes DWM honour that alpha.

use super::alpha::finish_pair;
use super::*;
use std::cell::Cell;
use windows::Win32::Graphics::Gdi::GdiFlush;

/// What the alpha pass needs to know. Colours are 0xRRGGBB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Spec {
    /// Background colour, laid under the content at `bg_a`.
    pub bg: u32,
    pub bg_a: u8,
    /// 1 px outline colour, used only with `round`.
    pub border: u32,
    /// Rounded, outlined, transparent-outside shape (a floating bar) with this radius in px; a
    /// radius of 0 is the plain 1 px outline of a popup.
    pub round: Option<i32>,
}

#[derive(Clone, Copy)]
pub(crate) enum Slot {
    Bar = 0,
    Popup = 1,
    Start = 2,
}

/// The black-pass and white-pass DIBs of one slot.
struct Surf {
    bmp: [HBITMAP; 2],
    bits: [*mut c_void; 2],
    w: i32,
    h: i32,
}

thread_local! {
    static SURFS: RefCell<[Option<Surf>; 3]> = const { RefCell::new([None, None, None]) };
    /// Slots whose frame was un-extended after a DIB failure and must be extended again on the
    /// next successful alpha frame.
    static UNEXTENDED: Cell<[bool; 3]> = const { Cell::new([false; 3]) };
}

fn set_unextended(slot: Slot, v: bool) {
    let mut a = UNEXTENDED.get();
    a[slot as usize] = v;
    UNEXTENDED.set(a);
}

/// Free the cached DIBs of `slot` (window closed, or the path went back to opaque).
pub(crate) fn release(slot: Slot) {
    let old = SURFS.with(|s| s.borrow_mut()[slot as usize].take());
    if let Some(o) = old {
        // SAFETY: the `Surf` was removed from `SURFS`, so its two DIBs are owned here and unselected.
        unsafe {
            for b in o.bmp {
                let _ = DeleteObject(b.into());
            }
        }
    }
}

/// Discard a frame buffer as soon as the window's dimensions change, even if paint is delayed.
pub(crate) fn release_if_resized(slot: Slot, w: i32, h: i32) {
    let resized = SURFS.with(|s| s.borrow()[slot as usize].as_ref().is_some_and(|x| x.w != w || x.h != h));
    if resized {
        release(slot);
    }
}

/// # Safety
///
/// Creates an owned top-down 32-bit DIB section of `w` by `h` pixels; caller frees the `HBITMAP`.
unsafe fn make_dib(w: i32, h: i32) -> Option<(HBITMAP, *mut c_void)> {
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
    Some((bmp, bits))
}

type Pair = ([HBITMAP; 2], [*mut c_void; 2]);

/// The DIB pair for `slot` at `w` by `h`, made again only when the size changed.
///
/// # Safety
///
/// Must run on the UI thread; returned handles and pixel pointers stay valid until `release(slot)` or a later `surf` call for the same slot with a different size.
unsafe fn surf(slot: Slot, w: i32, h: i32) -> Option<Pair> {
    if let Some(r) =
        SURFS.with(|s| s.borrow()[slot as usize].as_ref().filter(|x| x.w == w && x.h == h).map(|x| (x.bmp, x.bits)))
    {
        return Some(r);
    }
    release(slot);
    let (a, pa) = make_dib(w, h)?;
    let Some((b, pb)) = make_dib(w, h) else {
        let _ = DeleteObject(a.into());
        return None;
    };
    SURFS.with(|s| s.borrow_mut()[slot as usize] = Some(Surf { bmp: [a, b], bits: [pa, pb], w, h }));
    Some(([a, b], [pa, pb]))
}

/// A frame being drawn. `mem` is the DC to paint into. Draw it once per `passes()`, calling
/// `select(pass)` first and using `bg(pass, ..)` wherever the bar colour is painted.
pub(crate) struct Frame {
    pub mem: HDC,
    old: HGDIOBJ,
    /// The bitmap to delete at the end: only the opaque path owns one.
    owned: Option<HBITMAP>,
    spec: Option<Spec>,
    bmps: [HBITMAP; 2],
    bits: [*mut c_void; 2],
    w: i32,
    h: i32,
}

impl Frame {
    /// 1 for the opaque path, 2 (over black, over white) for the alpha path.
    pub(crate) fn passes(&self) -> usize {
        if self.spec.is_some() {
            2
        } else {
            1
        }
    }

    /// True on the alpha path: text is then drawn with `State::font_aa`.
    pub(crate) fn alpha(&self) -> bool {
        self.spec.is_some()
    }

    /// Point `mem` at the bitmap of `pass`.
    ///
    /// # Safety
    ///
    /// `self.mem` must be a live DC from `begin`, `pass < 2`, and the DIBs in `self.bmps` still alive.
    pub(crate) unsafe fn select(&self, pass: usize) {
        if self.spec.is_some() {
            SelectObject(self.mem, self.bmps[pass].into());
        }
    }

    /// The colour to paint in `pass` for `argb` (0xAARRGGBB) to land at its own alpha. Alpha
    /// path only: the opaque path has one pass, over black.
    pub(crate) fn ink(&self, pass: usize, argb: u32) -> COLORREF {
        rgb(super::alpha::ink(argb, pass))
    }

    /// The colour to paint "background" with in `pass`: `real` on the opaque path, else the
    /// pass colour (`end` lays the real background under the recovered result itself).
    pub(crate) fn bg(&self, pass: usize, real: COLORREF) -> COLORREF {
        match (self.spec.is_some(), pass) {
            (false, _) => real,
            (true, 0) => COLORREF(0),
            (true, _) => COLORREF(0xFF_FFFF),
        }
    }
}

/// Start a frame of `w` by `h` for the window DC `hdc`. `spec` None is the opaque path, with no
/// cached DIB kept; Some is the alpha path, falling back to opaque if the DIBs cannot be made
/// (the extended frame is then undone so the opaque bitmap does not go out with alpha 0, and
/// extended again by the next frame whose DIBs can be made). An empty size changes nothing.
///
/// # Safety
///
/// `hdc` must be a live destination DC on the UI thread; finish the `Frame` with `end` or `cancel` before `release(slot)` or another `begin` for the same slot (which can release its DIBs).
pub(crate) unsafe fn begin(slot: Slot, hdc: HDC, w: i32, h: i32, spec: Option<Spec>) -> Frame {
    let mem = CreateCompatibleDC(Some(hdc));
    let sized = w > 0 && h > 0;
    let dib = match spec {
        Some(_) if sized => surf(slot, w, h),
        _ => None,
    };
    let (bmps, owned, bits, spec) = match dib {
        Some((b, bits)) => {
            if UNEXTENDED.get()[slot as usize] {
                set_unextended(slot, false);
                material::reextend(WindowFromDC(hdc));
            }
            (b, None, bits, spec)
        }
        None => {
            release(slot);
            if spec.is_some() && sized {
                set_unextended(slot, true);
                material::unextend(WindowFromDC(hdc));
            }
            let b = CreateCompatibleBitmap(hdc, w, h);
            ([b; 2], Some(b), [std::ptr::null_mut(); 2], None)
        }
    };
    let old = SelectObject(mem, bmps[0].into());
    Frame { mem, old, owned, spec, bmps, bits, w, h }
}

/// # Safety
///
/// `f.mem` must be a live DC created by `begin` with `f.old` still valid to select back before deleting `f.mem`.
unsafe fn free(f: &Frame) {
    SelectObject(f.mem, f.old);
    if let Some(b) = f.owned {
        let _ = DeleteObject(b.into());
    }
    let _ = DeleteDC(f.mem);
}

/// Drop a frame that drew nothing, without touching the window.
///
/// # Safety
///
/// `f` must be a live `Frame` from `begin` whose DC and owned bitmap have not been freed yet.
pub(crate) unsafe fn cancel(f: Frame) {
    free(&f);
}

/// Finish the frame: alpha recovery if needed, copy to the window, free the per-paint objects.
///
/// # Safety
///
/// `f` must be a live `Frame` from `begin` whose cached DIBs are still alive, and `hdc` the live target DC.
pub(crate) unsafe fn end(f: Frame, hdc: HDC) {
    if let Some(spec) = &f.spec {
        // GDI batches drawing calls; the pixels must be complete before they are read here.
        let _ = GdiFlush();
        let n = (f.w * f.h) as usize;
        // SAFETY: each `bits` points to the w*h 32-bit pixels of a DIB that stays alive until
        // `release`; they are two distinct sections and nothing else touches them in this paint.
        let black = std::slice::from_raw_parts_mut(f.bits[0] as *mut u32, n);
        let white = std::slice::from_raw_parts(f.bits[1] as *const u32, n);
        finish_pair(black, white, f.w, f.h, spec);
        SelectObject(f.mem, f.bmps[0].into());
    }
    let _ = BitBlt(hdc, 0, 0, f.w, f.h, Some(f.mem), 0, 0, SRCCOPY);
    free(&f);
}
