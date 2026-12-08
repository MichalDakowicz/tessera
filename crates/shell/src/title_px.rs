//! Window title lengths for bar layout, measured in the fonts bar paint draws titles with.

use super::*;

/// The fonts `labels::draw_title` may write a side-bar title in: the opaque and alpha paths.
pub(crate) fn fonts(s: &State) -> [HFONT; 2] {
    [s.font_v, s.font_v_aa]
}

/// Length of `title` along a titled button, px: the longest of its extents in `fonts`, the
/// rotated fonts side-bar paint cuts it in, so layout never gives a title less room than paint
/// needs. Rotated glyphs can run longer than upright ones (at 200 % "AAAA" is 64 px rotated
/// and 60 px upright). Horizontal layout only checks that it is non-zero.
///
/// # Safety
///
/// `fonts` are live `HFONT`s (or null). Measured on a screen DC: nothing is drawn or pumped,
/// and each font is selected out again before `ReleaseDC`.
pub(crate) unsafe fn measure(fonts: [HFONT; 2], title: &str) -> i32 {
    if title.is_empty() {
        return 0;
    }
    let t: Vec<u16> = title.encode_utf16().collect();
    let dc = GetDC(None);
    let mut px = 0;
    for font in fonts {
        let old = SelectObject(dc, font.into());
        let mut size = SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &t, &mut size);
        SelectObject(dc, old);
        px = px.max(size.cx);
    }
    ReleaseDC(None, dc);
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Extent of `text` in `font` on an offscreen DC, the way `labels::text_down` measures it.
    unsafe fn offscreen_px(font: HFONT, text: &str) -> i32 {
        let t: Vec<u16> = text.encode_utf16().collect();
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, font.into());
        let mut size = SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &t, &mut size);
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        size.cx
    }

    /// Side-bar layout gets the rotated length paint cuts against, not the upright one, which
    /// can be shorter (60 px against 64 px for "AAAA" at 200 %) and made paint add an ellipsis
    /// to a title that had room.
    #[test]
    fn titles_are_measured_in_the_rotated_paint_fonts() {
        unsafe {
            for dpi in [96u32, 120, 144, 192, 288] {
                let natural = FONT_QUALITY(CLEARTYPE_NATURAL_QUALITY as u8);
                let v = [dpi::make_font(dpi, CLEARTYPE_QUALITY, 2700), dpi::make_font(dpi, natural, 2700)];
                for title in ["AAAA", "Document - Notepad", "Ünïcödé — ×÷ 𝄞 titles", "WWWWWWWWWWWWiiiiii"] {
                    let px = measure(v, title);
                    let painted = v.map(|f| offscreen_px(f, title));
                    assert_eq!(px, painted[0].max(painted[1]), "dpi {dpi} {title:?}");
                    assert!(px > 0);
                }
                assert_eq!(measure(v, ""), 0);
                for f in v {
                    let _ = DeleteObject(f.into());
                }
            }
        }
    }
}
