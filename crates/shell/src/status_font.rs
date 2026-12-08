//! The status cells' one shared glyph font, Segoe Fluent Icons or Segoe MDL2 Assets, and the
//! paint of a cell's glyph (or its text label when the font cannot draw it). Made with the
//! alpha path's text quality so one handle serves both paint passes.

use super::*;
use crate::status_cover::{prefer_fluent, resolve, Cover, Draw};
use crate::status_glyph::{self, Status, GLYPHS};
use crate::status_layout::StatusItem;

/// Glyph em size, DIP.
const GLYPH: i32 = 16;

/// The glyph font and which status glyphs it can draw. The default (no font, nothing covered)
/// draws every cell's label in the bar font.
#[derive(Default)]
pub(crate) struct GlyphFont {
    pub font: HFONT,
    pub cover: Cover,
}

/// The glyph font for `dpi`: Segoe Fluent Icons, or Segoe MDL2 Assets when it can draw more of
/// the status glyphs.
///
/// # Safety
///
/// Called on the UI thread; the caller frees the result with `free` after its last use.
pub(crate) unsafe fn create(dpi: u32) -> GlyphFont {
    let dc = CreateCompatibleDC(None);
    let fluent = make(dpi, w!("Segoe Fluent Icons"));
    let mut best = GlyphFont { font: fluent, cover: coverage(dc, fluent) };
    if best.cover != Cover::ALL {
        let mdl2 = make(dpi, w!("Segoe MDL2 Assets"));
        let other = GlyphFont { font: mdl2, cover: coverage(dc, mdl2) };
        let (keep, drop) = if prefer_fluent(best.cover, other.cover) { (best, other) } else { (other, best) };
        free(drop);
        best = keep;
    }
    if !dc.is_invalid() {
        let _ = DeleteDC(dc);
    }
    best
}

/// Release `f`'s font, if any.
///
/// # Safety
///
/// No DC still has the font selected and no paint uses it afterwards.
pub(crate) unsafe fn free(f: GlyphFont) {
    if !f.font.is_invalid() {
        let _ = DeleteObject(f.font.into());
    }
}

unsafe fn make(dpi: u32, face: PCWSTR) -> HFONT {
    let quality = FONT_QUALITY(CLEARTYPE_NATURAL_QUALITY as u8);
    CreateFontW(
        -layout::scale(GLYPH, dpi),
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
        face,
    )
}

/// Which of `GLYPHS` `font` has. A face the mapper substituted covers none of them. `dc` is a
/// private memory DC (or invalid when it could not be made); its selection is restored.
unsafe fn coverage(dc: HDC, font: HFONT) -> Cover {
    if dc.is_invalid() || font.is_invalid() {
        return Cover::default();
    }
    let old = SelectObject(dc, font.into());
    if old.is_invalid() {
        return Cover::default();
    }
    let mut idx = [0xFFFFu16; GLYPHS.len()];
    let n = GetGlyphIndicesW(
        dc,
        PCWSTR(GLYPHS.as_ptr()),
        GLYPHS.len() as i32,
        idx.as_mut_ptr(),
        GGI_MARK_NONEXISTING_GLYPHS,
    );
    SelectObject(dc, old);
    if n != GLYPHS.len() as u32 {
        return Cover::default();
    }
    Cover::from_indices(&idx)
}

/// Draw `item`'s glyph for the snapshots in `s`, centred in `face`, in the DC's text colour.
///
/// # Safety
///
/// `dc` is a paint pass DC with the bar font, text colour and transparent background selected;
/// `f` is alive. The DC's font selection is restored before returning.
pub(crate) unsafe fn draw(dc: HDC, item: StatusItem, s: &Status, f: &GlyphFont, face: &RECT) {
    let flags = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
    let mut r = *face;
    match resolve(item, status_glyph::glyph(item, s), f.cover) {
        Draw::Glyph(cp) => {
            let old = SelectObject(dc, f.font.into());
            DrawTextW(dc, &mut [cp], &mut r, flags);
            SelectObject(dc, old);
        }
        // Upright in the bar font, which the pass has selected.
        Draw::Label(label) => text(dc, label, &mut r, flags),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status_glyph::cp;

    #[test]
    fn installed_icon_font_draws_the_status_glyphs() {
        // SAFETY: the font is freed below and never selected into a live DC.
        let f = unsafe { create(144) };
        assert!(!f.font.is_invalid());
        // Fluent draws all of them; MDL2 (Windows 10) all but VolumeDisabled, which falls back to Mute.
        assert!(f.cover.count() >= GLYPHS.len() as u32 - 1, "{} glyphs", f.cover.count());
        assert!(f.cover.has(cp::MUTE));
        // SAFETY: nothing uses the font any more.
        unsafe { free(f) };
    }
}
