//! GDI drawing on the DC a `Round` draws to, between its GDI+ fills.

use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::Graphics::GdiPlus::*;

use super::{graphics, made, Round};

/// A DC lent by `GdipGetDC`, given back by `GdipReleaseDC` when dropped, also when the GDI
/// drawing between unwinds.
struct Lent {
    g: *mut GpGraphics,
    dc: HDC,
}

impl Drop for Lent {
    fn drop(&mut self) {
        // SAFETY: `dc` was lent by `g` through `GdipGetDC`, and `g` stays live while the `Round`
        // that made this value is borrowed; the DC is given back exactly once, here.
        unsafe {
            GdipReleaseDC(self.g, self.dc);
        }
    }
}

impl Round {
    /// Run GDI drawing `f` on the DC this graphics draws to, lent by `GdipGetDC`: GDI+ work
    /// queued so far lands first, and no GDI+ call runs on the graphics until `f` returns. GDI
    /// must not draw on that DC any other way while the graphics is live (KB 311221), so when
    /// the graphics cannot lend it, it is flushed and deleted, `f` draws on the DC itself, and
    /// a new graphics is made for the fills after it.
    ///
    /// # Safety
    ///
    /// GDI+ and the DC passed to `Round::new` must still be live, with the target bitmap selected.
    /// `f` may draw on the DC it is given and restore what it selects, but not keep it or free it.
    pub unsafe fn gdi<R>(&mut self, f: impl FnOnce(HDC) -> R) -> R {
        let mut dc = HDC::default();
        if !self.g.is_null() && GdipGetDC(self.g, &mut dc) == Status(0) && !dc.is_invalid() {
            let lent = Lent { g: self.g, dc };
            return f(lent.dc);
        }
        self.end_graphics();
        let out = f(self.target);
        // Null when it cannot be made: later fills on it fail and draw nothing.
        made(1);
        self.g = graphics(self.target);
        out
    }

    /// Flush and delete the graphics, so nothing but GDI draws on the target until a new one is
    /// made.
    unsafe fn end_graphics(&mut self) {
        if !self.g.is_null() {
            GdipFlush(self.g, FlushIntentionSync);
            GdipDeleteGraphics(self.g);
            self.g = std::ptr::null_mut();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Gdi::*;

    /// A 32 x 32 DIB selected into a memory DC, freed on drop.
    struct Target {
        dc: HDC,
        bmp: HBITMAP,
        old: HGDIOBJ,
    }

    impl Target {
        unsafe fn new() -> Target {
            crate::logo::startup();
            let dc = CreateCompatibleDC(None);
            let screen = GetDC(None);
            let bmp = CreateCompatibleBitmap(screen, 32, 32);
            ReleaseDC(None, screen);
            let old = SelectObject(dc, bmp.into());
            Target { dc, bmp, old }
        }
    }

    impl Drop for Target {
        fn drop(&mut self) {
            // SAFETY: the DC and bitmap were made by `new` and are freed once, bitmap deselected first.
            unsafe {
                SelectObject(self.dc, self.old);
                let _ = DeleteObject(self.bmp.into());
                let _ = DeleteDC(self.dc);
            }
        }
    }

    /// The lent DC goes back to the graphics even when the GDI drawing unwinds, so the next
    /// call borrows it again instead of finding the graphics still busy.
    #[test]
    fn lent_dc_is_released_when_gdi_drawing_unwinds() {
        unsafe {
            let t = Target::new();
            let mut round = Round::new(t.dc).expect("GDI+ graphics");
            let g = round.g;
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                round.gdi(|dc| {
                    assert_ne!(dc, HDC::default());
                    panic!("drawing failed");
                })
            }));
            assert!(r.is_err());
            let mut dc = HDC::default();
            assert_eq!(GdipGetDC(g, &mut dc), Status(0), "the DC was given back");
            GdipReleaseDC(g, dc);
            assert_eq!(round.g, g, "the graphics was kept");
        }
    }

    /// When there is no graphics to lend a DC, GDI draws on the target itself and fills after it
    /// get a new graphics.
    #[test]
    fn gdi_without_a_graphics_draws_on_the_target_and_makes_a_new_one() {
        unsafe {
            let t = Target::new();
            let mut round = Round::new(t.dc).expect("GDI+ graphics");
            round.end_graphics();
            assert!(round.g.is_null());
            let seen = round.gdi(|dc| dc);
            assert_eq!(seen, t.dc);
            assert!(!round.g.is_null(), "a new graphics was made");
            // The new graphics lends its DC from now on and is kept.
            let g = round.g;
            round.gdi(|dc| assert!(!dc.is_invalid()));
            assert_eq!(round.g, g);
        }
    }
}
