//! Offscreen grid popup paint: background, holes, hover and pressed faces, focus ring, scroll
//! thumb, icons and labels, in the three popover styles and at 100 % and 150 %.

use super::*;
use tessera_core::PopoverStyle;

/// A 2 x 2 grid with a hole at slot 1 and a long label in slot 2.
fn config(style: PopoverStyle) -> Config {
    let app = |label: &str| Slot::App { path: "missing.exe".into(), label: Some(label.into()) };
    let mut cfg = Config {
        grids: vec![Grid {
            name: "Agents".into(),
            placement: Placement::NextToStart,
            columns: 2,
            rows: 2,
            slots: vec![app("One"), Slot::Empty, app("A very long application name that cannot fit on two lines")],
        }],
        ..Default::default()
    };
    cfg.theme.popover_style = style;
    cfg
}

struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
}

impl Canvas {
    /// # Safety
    ///
    /// Use and drop on this thread.
    unsafe fn new(w: i32, h: i32) -> Canvas {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        ReleaseDC(None, screen);
        assert!(!dc.is_invalid() && !bitmap.is_invalid());
        let old = SelectObject(dc, bitmap.into());
        Canvas { dc, bitmap, old }
    }

    /// Whether anything in `r` differs from `bg`.
    unsafe fn drawn(&self, r: &RECT, bg: COLORREF) -> bool {
        (r.left..r.right).any(|x| (r.top..r.bottom).any(|y| GetPixel(self.dc, x, y) != bg))
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: both were made by `new` and are deleted once, the bitmap deselected first.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

#[test]
fn tiles_paint_their_states_in_both_styles_and_scales() {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

    // SAFETY: The test owns its COM initialisation and every GDI object stays on this thread.
    // GDI+ is left running, as shutting it down could pull it from under another test.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        logo::startup();
        let runs = [
            (PopoverStyle::Windows, 96),
            (PopoverStyle::Windows, 144),
            (PopoverStyle::Compact, 96),
            (PopoverStyle::Square, 96),
        ];
        for (style, dpi) in runs {
            let cfg = config(style);
            let look = STATE.with(|s| {
                let mut s = s.borrow_mut();
                reload::install_config(&mut s, &cfg, true);
                s.dpi = dpi;
                Look::new(&s)
            });
            let (st, m) = (look.st, look.st.m);
            // The 1 px outline a square popup's client carries; the rounded styles' lies outside.
            let line = i32::from(cfg.theme.popover_style == PopoverStyle::Square);
            let font = look.caption(HFONT::default());
            let mut grid = GridPopup::new(0, &cfg.grids[0], &m, (2000, 2000));
            grid.icons.load_fallbacks(m.tile_icon);
            let (w, h) = grid.layout.size;
            assert_eq!((w, h), (2 * m.tile_w + 2 * m.flyout_pad, 2 * m.tile_h + 2 * m.flyout_pad));
            let client = RECT { right: w, bottom: h, ..Default::default() };
            let canvas = Canvas::new(w, h);
            let bg = rgb(st.c.flyout);
            let paint = |grid: &GridPopup| {
                fill(canvas.dc, &client, bg);
                pass(canvas.dc, &client, grid, &st, font, line);
            };
            let [first, hole, long] = [0, 1, 2].map(|i| grid.layout.tile(&m, i).unwrap());
            // Just inside the face, left of the icon and above the label.
            let face_at = |r: &RECT| GetPixel(canvas.dc, r.left + m.item_radius + 1, r.top + m.item_radius + 1);
            // The middle of the outer ring above the face.
            let ring_at = |r: &RECT| GetPixel(canvas.dc, (r.left + r.right) / 2, r.top - m.focus_inner - 1);

            paint(&grid);
            assert_eq!(face_at(&first.face), bg);
            for tile in [&first, &long] {
                assert!(canvas.drawn(&tile.icon, bg), "fallback icon");
                assert!(canvas.drawn(&tile.label, bg), "label");
            }
            assert!(!canvas.drawn(&hole.cell, bg), "a hole draws nothing");
            // The long label stays inside its cell: the pad around the grid is untouched.
            assert!(!canvas.drawn(&RECT { right: m.flyout_pad, ..client }, bg));
            assert!(!canvas.drawn(&RECT { top: h - m.flyout_pad, ..client }, bg));

            grid.hover = Some(0);
            paint(&grid);
            assert_eq!(face_at(&first.face), rgb(st.c.flyout_hover));
            grid.down = Some(0);
            paint(&grid);
            assert_eq!(face_at(&first.face), rgb(st.c.flyout_pressed));
            // Dragged off the held tile: plain again.
            grid.hover = None;
            paint(&grid);
            assert_eq!(face_at(&first.face), bg);
            // A hole never highlights.
            (grid.hover, grid.down) = (Some(1), None);
            paint(&grid);
            assert!(!canvas.drawn(&hole.cell, bg));

            // The ring follows the focused tile (the first on open), only once asked for.
            assert_eq!(ring_at(&first.face), bg);
            grid.ring = true;
            paint(&grid);
            assert_eq!(ring_at(&first.face), rgb(st.c.focus_outer));
            assert_eq!(ring_at(&long.face), bg);
            // Only an outline: the gap inside it and the face keep what is behind, as on glass.
            let behind = COLORREF(0x0080_4020);
            fill(canvas.dc, &client, behind);
            pass(canvas.dc, &client, &grid, &st, font, line);
            assert_eq!(ring_at(&first.face), rgb(st.c.focus_outer));
            assert_eq!(face_at(&first.face), behind);
            let mid = (first.face.left + first.face.right) / 2;
            assert_eq!(GetPixel(canvas.dc, mid, first.face.top - m.focus_inner), behind);

            // Room for one row only: a thumb in the gutter.
            let mut short = GridPopup::new(0, &cfg.grids[0], &m, (2000, m.tile_h + 2 * m.flyout_pad));
            short.icons.load_fallbacks(m.tile_icon);
            let thumb = short.layout.thumb(&m, line).unwrap();
            let (w, h) = short.layout.size;
            let small = Canvas::new(w, h);
            let client = RECT { right: w, bottom: h, ..Default::default() };
            fill(small.dc, &client, bg);
            pass(small.dc, &client, &short, &st, font, line);
            assert!(small.drawn(&thumb, bg), "scroll thumb");
            // The thumb stays clear of the outline column.
            assert!(thumb.right <= w - line);
        }
        CoUninitialize();
    }
}

#[test]
fn only_clamped_cells_clip_their_icon() {
    use popup_grid_layout::Layout;

    let m = popover::Px::new(&tessera_core::WINDOWS.metrics, 96);
    let client = |l: &Layout| RECT { right: l.size.0, bottom: l.size.1, ..Default::default() };
    let roomy = Layout::new(&m, 2, 4, (2000, 2000));
    assert!(!needs_clip(&roomy.tile(&m, 0).unwrap(), &client(&roomy)));
    // A work area under one tile high clamps the cell below its icon.
    let tiny = Layout::new(&m, 2, 4, (30, 30));
    assert!(needs_clip(&tiny.tile(&m, 0).unwrap(), &client(&tiny)));
}

#[test]
fn a_group_page_paints_its_back_row_divider_and_empty_message() {
    // SAFETY: as above; GDI+ is started once and left running.
    unsafe {
        logo::startup();
        let mut cfg = config(PopoverStyle::Windows);
        cfg.grids[0].slots = vec![Slot::Group { label: "Games".into(), items: vec![] }];
        let look = STATE.with(|s| {
            let mut s = s.borrow_mut();
            reload::install_config(&mut s, &cfg, true);
            s.dpi = 96;
            Look::new(&s)
        });
        let (st, m) = (look.st, look.st.m);
        let mut grid = GridPopup::new(0, &cfg.grids[0], &m, (2000, 2000));
        assert_eq!(grid.act(&m, 0), (None, true));
        let (row, face) = grid.layout.back(&m).unwrap();
        let (w, h) = grid.layout.size;
        let client = RECT { right: w, bottom: h, ..Default::default() };
        let canvas = Canvas::new(w, h);
        let (bg, line) = (rgb(st.c.flyout), COLORREF(0x0012_3456));
        let paint = |grid: &GridPopup| {
            fill(canvas.dc, &client, bg);
            chrome(canvas.dc, grid, &st, [look.body(HFONT::default()), look.caption(HFONT::default())], line);
        };
        paint(&grid);
        assert_eq!(GetPixel(canvas.dc, row.left, row.bottom - 1), line, "divider");
        assert!(canvas.drawn(&face, bg), "the back arrow and name");
        assert!(canvas.drawn(&grid.layout.viewport, bg), "the empty message");
        let inside = |r: &RECT| GetPixel(canvas.dc, r.right - m.item_radius - 1, r.top + m.item_radius + 1);
        assert_eq!(inside(&face), bg);
        grid.hover = Some(popup_grid::BACK);
        paint(&grid);
        assert_eq!(inside(&face), rgb(st.c.flyout_hover));
        grid.ring = true;
        paint(&grid);
        assert_eq!(
            GetPixel(canvas.dc, (face.left + face.right) / 2, face.top - m.focus_inner - 1),
            rgb(st.c.focus_outer)
        );
    }
}
