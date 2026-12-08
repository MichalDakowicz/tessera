//! Offscreen paint of a folder page's status and Explorer row.

use super::*;
use popup_grid_model::Model;

/// A memory DC with a bitmap of its own, deleted on drop.
struct Canvas(HDC, HBITMAP, HGDIOBJ);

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
        Canvas(dc, bitmap, old)
    }

    /// Whether anything in `r` differs from `bg`.
    unsafe fn drawn(&self, r: &RECT, bg: COLORREF) -> bool {
        (r.left..r.right).any(|x| (r.top..r.bottom).any(|y| GetPixel(self.0, x, y) != bg))
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: both were made by `new` and are deleted once, the bitmap deselected first.
        unsafe {
            SelectObject(self.0, self.2);
            let _ = DeleteObject(self.1.into());
            let _ = DeleteDC(self.0);
        }
    }
}

#[test]
fn a_folder_page_draws_its_status_and_explorer_row() {
    // SAFETY: every GDI object stays on this thread; GDI+ is left running for other tests.
    unsafe {
        logo::startup();
        let look = STATE.with(|s| Look::new(&s.borrow()));
        let (st, m) = (look.st, look.st.m);
        let model = Model::open_root_folder("Docs".into(), r"C:\Docs".into());
        let mut grid = GridPopup::open(Kind::Pin(0), model, &m, (2000, 2000));
        let (w, h) = grid.layout.size;
        let canvas = Canvas::new(w, h);
        let bg = rgb(st.c.flyout);
        let fonts = [look.body(HFONT::default()), look.caption(HFONT::default())];
        let paint = |grid: &GridPopup| {
            fill(canvas.0, &RECT { right: w, bottom: h, ..Default::default() }, bg);
            draw(canvas.0, grid, &st, fonts, rgb(st.c.divider));
        };
        let (row, face) = grid.layout.foot(&m).unwrap();
        paint(&grid);
        assert!(canvas.drawn(&grid.layout.viewport, bg), "the loading message");
        assert!(canvas.drawn(&RECT { bottom: row.top + 1, ..row }, bg), "the divider");
        let inside = |r: &RECT| GetPixel(canvas.0, r.right - m.item_radius - 1, r.top + m.item_radius + 1);
        assert_eq!(inside(&face), bg, "no face until hovered");
        assert!(canvas.drawn(&RECT { top: row.top + 1, ..face }, bg), "the action's name");
        grid.hover = Some(EXPLORER);
        paint(&grid);
        assert_eq!(inside(&face), rgb(st.c.flyout_hover));
        grid.down = Some(EXPLORER);
        paint(&grid);
        assert_eq!(inside(&face), rgb(st.c.flyout_pressed));
        // The ring follows the keyboard focus, which the page put on the action.
        (grid.hover, grid.down, grid.ring) = (None, None, true);
        paint(&grid);
        let ring = GetPixel(canvas.0, (face.left + face.right) / 2, face.top - m.focus_inner - 1);
        assert_eq!(ring, rgb(st.c.focus_outer));
    }
}
