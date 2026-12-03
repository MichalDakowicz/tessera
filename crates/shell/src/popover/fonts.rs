//! GDI font handles owned by an open popover.

use windows::core::{w, PCWSTR};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateFontW, DeleteDC, DeleteObject, GetTextFaceW, SelectObject, CLEARTYPE_NATURAL_QUALITY,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, FONT_QUALITY, HDC, HFONT, OUT_DEFAULT_PRECIS,
};

use super::Px;

pub(crate) struct Fonts {
    pub body: HFONT,
    pub caption: HFONT,
    pub strong: HFONT,
    pub glyph: HFONT,
    /// The small glyph font of a section action's chevron (Start only).
    pub chevron: HFONT,
}

impl Fonts {
    /// Create all five popover fonts (Start) at their resolved pixel heights. A null handle
    /// indicates that GDI could not create the font. Alpha rendering uses the same text quality
    /// as the bar's two-pass alpha recovery.
    ///
    /// Treat the handles as borrowed. Restore any DC selections and destroy or reset controls
    /// using these fonts before dropping the owner.
    pub(crate) unsafe fn new(m: &Px, alpha: bool) -> Self {
        Self::make(m, alpha, true)
    }

    /// Only the two fonts a flyout draws with: `body` for rows and `caption` for secondary
    /// text. `strong`, `glyph` and `chevron` stay null. Same rules as `new`.
    pub(crate) unsafe fn flyout(m: &Px, alpha: bool) -> Self {
        Self::make(m, alpha, false)
    }

    unsafe fn make(m: &Px, alpha: bool, all: bool) -> Self {
        let quality = if alpha { FONT_QUALITY(CLEARTYPE_NATURAL_QUALITY as u8) } else { CLEARTYPE_QUALITY };
        let dc = CreateCompatibleDC(None);
        let text = |px, weight| font(dc, px, weight, quality, w!("Segoe UI Variable Text"), w!("Segoe UI"));
        let icons = |px| font(dc, px, 400, quality, w!("Segoe Fluent Icons"), w!("Segoe MDL2 Assets"));
        let fonts = Self {
            body: text(m.body_text, 400),
            caption: text(m.caption_text, 400),
            strong: if all { text(m.header_text, 600) } else { HFONT::default() },
            glyph: if all { icons(m.glyph) } else { HFONT::default() },
            chevron: if all { icons(m.chevron) } else { HFONT::default() },
        };
        if !dc.is_invalid() {
            let _ = DeleteDC(dc);
        }
        fonts
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for font in [self.body, self.caption, self.strong, self.glyph, self.chevron] {
            if !font.is_invalid() {
                // SAFETY: the popover owns this font and has finished using it.
                let _ = unsafe { DeleteObject(font.into()) };
            }
        }
    }
}

/// Try the preferred face and check that the font mapper realised it. `dc` is either a
/// private memory DC or invalid if its allocation failed. Both face names are NUL-terminated.
unsafe fn font(dc: HDC, px: i32, weight: i32, quality: FONT_QUALITY, preferred: PCWSTR, fallback: PCWSTR) -> HFONT {
    let make = |face| {
        CreateFontW(
            -px,
            0,
            0,
            0,
            weight,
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
    };
    if !dc.is_invalid() {
        let candidate = make(preferred);
        if !candidate.is_invalid() {
            if face_is(dc, candidate, preferred) {
                return candidate;
            }
            let _ = DeleteObject(candidate.into());
        }
    }
    make(fallback)
}

/// Realise a live font in the private DC and restore the previous selection before returning.
unsafe fn face_is(dc: HDC, font: HFONT, name: PCWSTR) -> bool {
    let old = SelectObject(dc, font.into());
    if old.is_invalid() {
        return false;
    }
    let mut buf = [0u16; 32];
    let n = GetTextFaceW(dc, Some(&mut buf));
    SelectObject(dc, old);
    let actual = buf.split(|&c| c == 0).next().unwrap_or_default();
    n > 0 && actual == name.as_wide()
}
