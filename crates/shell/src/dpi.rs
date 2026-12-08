//! Bar fonts and the DPI they are built for.

use super::*;

fn font_height(dpi: u32) -> i32 {
    -(9 * dpi as i32 / 72)
}

/// The bar font for `dpi` in `quality`, with its baseline turned by `angle` tenths of a degree.
///
/// # Safety
///
/// Called on the UI thread; the caller frees the font with `DeleteObject` after its last use.
pub(crate) unsafe fn make_font(dpi: u32, quality: FONT_QUALITY, angle: i32) -> HFONT {
    CreateFontW(
        font_height(dpi),
        0,
        angle,
        angle,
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
}

/// Called before the first config is applied, while the bar is still starting up.
pub(crate) unsafe fn init(hwnd: HWND) {
    let dpi = GetDpiForWindow(hwnd);
    set(if dpi == 0 { 96 } else { dpi });
}

/// Called on the UI thread with no edit control or paint still using the old fonts.
pub(crate) unsafe fn set(dpi: u32) {
    let natural = FONT_QUALITY(CLEARTYPE_NATURAL_QUALITY as u8);
    let font = make_font(dpi, CLEARTYPE_QUALITY, 0);
    let font_aa = make_font(dpi, natural, 0);
    // The vertical pair reads top to bottom. The alpha path handles grayscale fallback.
    let font_v = make_font(dpi, CLEARTYPE_QUALITY, 2700);
    let font_v_aa = make_font(dpi, natural, 2700);
    // The status glyph font exists only while some status item wants a cell.
    let want_glyphs = STATE.with(|s| s.borrow().status.mask != StatusMask::EMPTY);
    let glyphs = if want_glyphs { status_font::create(dpi) } else { Default::default() };
    free_fonts();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.dpi = dpi;
        s.status_font = glyphs;
        s.font = font;
        s.font_aa = font_aa;
        s.font_v = font_v;
        s.font_v_aa = font_v_aa;
        for win in &mut s.wins {
            win.title_px = title_px::measure([font_v, font_v_aa], &win.title);
        }
        s.invalidate_layout();
        s.img_px = 0; // Refresh both icon and logo images even if one size rounds to the old px.
    });
}

/// Release the fonts owned by STATE after their last use, on the UI thread.
pub(crate) unsafe fn free_fonts() {
    let (fonts, glyphs) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let glyphs = std::mem::take(&mut s.status_font);
        let fonts = [
            std::mem::take(&mut s.font),
            std::mem::take(&mut s.font_aa),
            std::mem::take(&mut s.font_v),
            std::mem::take(&mut s.font_v_aa),
        ];
        (fonts, glyphs)
    });
    status_font::free(glyphs);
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
