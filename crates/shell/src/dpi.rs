//! Bar fonts and the DPI they are built for.

use super::*;

fn font_height(dpi: u32) -> i32 {
    -(9 * dpi as i32 / 72)
}

/// Called before the first config is applied, while the bar is still starting up.
pub(crate) unsafe fn init(hwnd: HWND) {
    let dpi = GetDpiForWindow(hwnd);
    set(if dpi == 0 { 96 } else { dpi });
}

/// Called on the UI thread with no edit control or paint still using the old fonts.
pub(crate) unsafe fn set(dpi: u32) {
    let make_font = |quality| {
        CreateFontW(
            font_height(dpi),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            quality,
            0,
            w!("Segoe UI"),
        )
    };
    let font = make_font(CLEARTYPE_QUALITY);
    let font_aa = make_font(FONT_QUALITY(CLEARTYPE_NATURAL_QUALITY as u8));
    free_fonts();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.dpi = dpi;
        s.font = font;
        s.font_aa = font_aa;
        s.img_px = 0; // Refresh both icon and logo images even if one size rounds to the old px.
    });
}

/// Release the fonts owned by STATE after their last use, on the UI thread.
pub(crate) unsafe fn free_fonts() {
    let fonts = STATE.with(|s| {
        let mut s = s.borrow_mut();
        [std::mem::take(&mut s.font), std::mem::take(&mut s.font_aa)]
    });
    for font in fonts {
        if !font.is_invalid() {
            let _ = DeleteObject(font.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_font_scales_with_dpi() {
        assert_eq!([72, 96, 120, 144, 192].map(font_height), [-9, -12, -15, -18, -24]);
    }
}
