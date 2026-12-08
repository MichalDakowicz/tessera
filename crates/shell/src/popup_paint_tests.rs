//! Unit tests for `popup_paint`: the row icon drawn when no scaled image could be made.

use super::*;

#[test]
fn a_borrowed_icon_draws_without_entering_the_icon_cache() {
    let m = popover::Px::new(&tessera_core::WINDOWS.metrics, 96);
    // SAFETY: The test owns the icon, DC and bitmap, and deselects the bitmap before deleting it.
    unsafe {
        logo::startup();
        let rows = popup_rows::Rows::new(&m);
        let icon = CopyIcon(LoadIconW(None, IDI_APPLICATION).unwrap()).unwrap();
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let (w, h) = (rows.icon_x + rows.icon + 8, rows.row);
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        ReleaseDC(None, screen);
        assert!(!dc.is_invalid() && !bitmap.is_invalid());
        let old = SelectObject(dc, bitmap.into());
        let _ = PatBlt(dc, 0, 0, w, h, BLACKNESS);

        let cached = logo::cached();
        row_icon(dc, &rows, &RECT { left: 0, top: 0, right: w, bottom: h }, icon, None, true);
        assert_eq!(logo::cached(), cached);
        let drawn = (0..w).any(|x| (0..h).any(|y| GetPixel(dc, x, y) != COLORREF(0)));
        assert!(drawn);

        SelectObject(dc, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        let _ = DestroyIcon(icon);
    }
}
