//! Adjacent grid cells: offscreen paint on every edge, tooltip name and mouse buttons.

use super::*;

const EDGES: [Edge; 4] = [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right];

fn install(edge: Edge) {
    install_styled(edge, tessera_core::ButtonStyle::Windows);
}

fn install_styled(edge: Edge, style: tessera_core::ButtonStyle) {
    let grid = |placement, name: &str| Grid {
        name: name.into(),
        placement,
        columns: 1,
        rows: 1,
        slots: vec![Slot::App { path: "first.exe".into(), label: None }],
    };
    let mut cfg = Config {
        grids: vec![grid(Placement::NextToStart, "Agents"), grid(Placement::NextToTray, " Tools ")],
        ..Default::default()
    };
    cfg.taskbar.position = edge;
    cfg.taskbar.button_style = style;
    cfg.taskbar.show_clock = false;
    cfg.taskbar.floating = false;
    cfg.theme.backdrop = tessera_core::Backdrop::Solid;
    cfg.theme.opacity = 100;
    STATE.with(|s| reload::install_config(&mut s.borrow_mut(), &cfg, true));
}

fn client(edge: Edge) -> RECT {
    let (right, bottom) = if is_horizontal(edge) { (600, 56) } else { (56, 600) };
    RECT { right, bottom, ..Default::default() }
}

fn cells(c: RECT) -> Vec<(Kind, RECT)> {
    with_bar_layout(c, |_, layout| {
        layout.buttons.iter().filter(|b| matches!(b.kind, Kind::Grid(_))).map(|b| (b.kind, b.r)).collect()
    })
}

/// Paint the bar offscreen and return the colour of the cell's face and whether anything
/// other than that colour was drawn in its middle (the icon).
///
/// # Safety
///
/// GDI+ must be started.
unsafe fn painted(c: RECT, cell: RECT) -> (COLORREF, bool) {
    let screen = GetDC(None);
    let dc = CreateCompatibleDC(Some(screen));
    let bitmap = CreateCompatibleBitmap(screen, c.right, c.bottom);
    ReleaseDC(None, screen);
    assert!(!dc.is_invalid() && !bitmap.is_invalid());
    let old = SelectObject(dc, bitmap.into());
    paint_frame(dc, c);
    // Just inside the face (inset 4 px), left of the icon.
    let (cx, cy) = ((cell.left + cell.right) / 2, (cell.top + cell.bottom) / 2);
    let face = GetPixel(dc, cell.left + 7, cy);
    let icon = (cx - 12..cx + 12).any(|x| (cy - 12..cy + 12).any(|y| GetPixel(dc, x, y) != face));
    SelectObject(dc, old);
    let _ = DeleteObject(bitmap.into());
    let _ = DeleteDC(dc);
    (face, icon)
}

#[test]
fn cells_draw_the_icon_with_hover_and_pressed_faces_on_every_edge() {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

    // SAFETY: The test owns its COM initialisation and uses the icon only on this thread. GDI+ is
    // left running, as shutting it down could pull it from under another test.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        logo::startup();
        // The shell's own load. Its stock icon query can fail while other test threads use the
        // shell, and then gives the generic application icon.
        install(Edge::Bottom);
        grid_projection::sync_icon(true);
        let styles = [tessera_core::ButtonStyle::Windows, tessera_core::ButtonStyle::Classic];
        for (edge, style) in EDGES.into_iter().flat_map(|e| styles.clone().map(|s| (e, s))) {
            let classic = style.is_classic();
            install_styled(edge, style);
            let c = client(edge);
            let pal = STATE.with(|s| s.borrow().pal);
            let look = tessera_core::button_colours(&pal);
            let (hover_c, pressed_c) = if classic { (pal.hover, pal.pressed) } else { (look.hover, look.pressed) };
            let found = cells(c);
            assert_eq!(found.len(), 2);
            for &(kind, r) in &found {
                for (hover, pressed, colour) in [
                    (None, None, pal.bar_bg),
                    (Some(kind), None, hover_c),
                    (Some(kind), Some(kind), pressed_c),
                    // Dragged off a held cell: plain again.
                    (None, Some(kind), pal.bar_bg),
                ] {
                    STATE.with(|s| s.borrow_mut().pointer = pointer::Pointer { hover, pressed });
                    assert_eq!(painted(c, r), (rgb(colour), true));
                }
            }
        }
        // Freed while GDI+ is up, as at exit.
        logo::clear_cache();
        drop(STATE.with(|s| s.borrow_mut().grid_icon.take()));
        CoUninitialize();
    }
}

#[test]
fn tip_is_the_grid_name_on_every_edge() {
    for edge in EDGES {
        install(edge);
        let c = client(edge);
        let tips: Vec<String> = cells(c)
            .into_iter()
            .map(|(kind, _)| {
                let mut out = vec![];
                // SAFETY: A grid's text reads only STATE; no window is involved.
                unsafe { tooltip::fill_text(&mut out, kind, c) };
                assert_eq!(out.pop(), Some(0));
                String::from_utf16(&out).unwrap()
            })
            .collect();
        assert_eq!(tips, ["Agents", "Tools"]);
    }
}

#[test]
fn middle_and_right_clicks_find_no_window_and_left_opens_the_tiles() {
    install(Edge::Bottom);
    for (kind, _) in cells(client(Edge::Bottom)) {
        assert!(win_at(Some(kind)).is_none());
        assert!(button_windows(Some(kind)).is_empty());
        assert!(button_opens_popup(kind, false, 0), "left click opens the grid's tile popup");
    }
}
