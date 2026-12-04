//! The shared grid icon: the size it is scaled to and its paint when scaling failed.

use super::*;

/// # Safety
///
/// The returned icon is an owned copy of a system icon.
unsafe fn app_icon() -> HICON {
    CopyIcon(LoadIconW(None, IDI_APPLICATION).unwrap()).unwrap()
}

#[test]
fn scales_to_the_size_in_effect_after_the_query() {
    let cfg = Config {
        grids: vec![Grid {
            name: "Adjacent".into(),
            placement: Placement::NextToStart,
            columns: 1,
            rows: 1,
            slots: vec![Slot::App { path: "first.exe".into(), label: None }],
        }],
        ..Default::default()
    };
    STATE.with(|s| reload::install_config(&mut s.borrow_mut(), &cfg, true));
    // SAFETY: The icons are owned copies used on this thread. GDI+ is left running, as shutting
    // it down could pull it from under another test.
    unsafe {
        logo::startup();
        let before = STATE.with(|s| icon_px(&s.borrow()));
        // A DPI change dispatched while the query runs.
        sync_icon_with(true, || {
            STATE.with(|s| s.borrow_mut().dpi *= 2);
            app_icon()
        });
        let scaled = STATE.with(|s| s.borrow().grid_icon.as_ref().and_then(|i| i.img.as_ref()).map(|img| img.px));
        assert_eq!(scaled, Some(before * 2));
        drop(STATE.with(|s| s.borrow_mut().grid_icon.take()));
    }
}

#[test]
fn unscaled_icon_paints_centred_without_caching_an_image() {
    // SAFETY: The test owns the icon, DC and bitmap, and deselects the bitmap before deleting it.
    unsafe {
        logo::startup();
        let icon = GridIcon { icon: app_icon(), img: None };
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, 48, 48);
        ReleaseDC(None, screen);
        assert!(!dc.is_invalid() && !bitmap.is_invalid());
        let old = SelectObject(dc, bitmap.into());
        let _ = PatBlt(dc, 0, 0, 48, 48, BLACKNESS);

        let cached = logo::cached();
        icon.draw(dc, &RECT { left: 0, top: 0, right: 48, bottom: 48 }, 24);
        assert_eq!(logo::cached(), cached);
        let drawn = |x, y| GetPixel(dc, x, y) != COLORREF(0);
        let pixels = (0..48).flat_map(|x| (0..48).map(move |y| (x, y))).filter(|&(x, y)| drawn(x, y));
        let mut any = false;
        for (x, y) in pixels {
            assert!((12..36).contains(&x) && (12..36).contains(&y), "{x},{y}");
            any = true;
        }
        assert!(any);

        SelectObject(dc, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
    }
}
