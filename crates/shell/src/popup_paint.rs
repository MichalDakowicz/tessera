//! Popup painting: group items, or the window list and overflow rows, in the open popup's
//! resolved popover style (flyout fill, rounded hover and pressed rows, Body text, scroll thumb).
//! A grid popup shares the frame and fill; `popup_grid_paint.rs` draws its tiles.

use super::*;
use crate::popover::corners;

pub(crate) unsafe fn paint_popup(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    // A replaced popup keeps its last frame; the shared surface now belongs to its replacement.
    if popup::superseded(hwnd) {
        let _ = EndPaint(hwnd, &ps);
        return;
    }
    let c = client_rect(hwnd);
    let spec = STATE.with(|s| {
        let s = s.borrow();
        match s.popup_look.as_ref() {
            Some(l) => material::popover_spec(&s, &l.st, l.outline, l.st.c.flyout, l.backdrop),
            None => material::spec(&s, false),
        }
    });
    let frame = surface::begin(surface::Slot::Popup, hdc, c.right, c.bottom, spec);
    let hdc_win = hdc;
    let hdc = frame.mem;
    // Nothing to draw (the popup state is already gone): leave the window as it is.
    let gone = STATE.with(|s| {
        let s = s.borrow();
        (s.popup.is_none() && s.popup_grid.is_none()) || s.popup_look.is_none()
    });
    if gone {
        surface::cancel(frame);
        let _ = EndPaint(hwnd, &ps);
        return;
    }
    for pass in 0..frame.passes() {
        frame.select(pass);
        STATE.with(|s| {
            let s = s.borrow();
            let Some(look) = s.popup_look.as_ref() else { return };
            // The style's fonts, or the bar's font if GDI could not make them.
            let bar_font = if frame.alpha() { s.font_aa } else { s.font };
            if let Some(grid) = s.popup_grid.as_ref() {
                fill(hdc, &c, frame.bg(pass, rgb(look.st.c.flyout)));
                popup_grid_paint::pass(
                    hdc,
                    &c,
                    grid,
                    &look.st,
                    look.caption(bar_font),
                    look.outline.width(frame.alpha()),
                );
                let divider =
                    if frame.alpha() { frame.ink(pass, look.st.c.divider_glass) } else { rgb(look.st.c.divider) };
                let fonts = [look.body(bar_font), look.caption(bar_font)];
                popup_grid_paint::chrome(hdc, grid, &look.st, fonts, divider);
                popup_grid_footer::draw(hdc, grid, &look.st, fonts, divider);
                // Last, over the tiles and thumb, so a square popup always has its outline.
                look.outline.draw(hdc, &c, rgb(look.st.c.border), frame.alpha());
                return;
            }
            let Some((pin, hover)) = s.popup else { return };
            let (p, rows) = (&look.st.c, look.rows);
            fill(hdc, &c, frame.bg(pass, rgb(p.flyout)));
            let old = SelectObject(hdc, look.caption(bar_font).into());
            SetBkMode(hdc, TRANSPARENT);
            let len = popup_len(&s, pin);
            if len == 0 {
                SetTextColor(hdc, rgb(p.text_secondary));
                let inset = rows.empty_inset();
                let mut r = RECT { left: c.left + inset, right: c.right - inset, ..c };
                let flags = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
                text(hdc, popup_look::EMPTY, &mut r, flags);
            }
            SelectObject(hdc, look.body(bar_font).into());
            SetTextColor(hdc, rgb(p.text));
            let view = s.popup_view;
            let shown = view.rows(len);
            let hover_fill = if hover.is_some() && s.popup_down == hover { p.flyout_pressed } else { p.flyout_hover };
            // All of this pass's rounded fills go first, through one GDI+ graphics that is
            // deleted before any GDI icon or text is drawn, so GDI+ cannot paint over them later.
            let hovered = hover.filter(|i| shown.contains(i) && *i < len).map(|i| rows.rect(view, i, c.right));
            let thumb = rows.thumb(view, len, c.right, c.bottom, look.outline.width(frame.alpha()));
            if hovered.is_some() || thumb.is_some() {
                if let Some(mut g) = logo::Round::new(hdc) {
                    if let Some(r) = hovered {
                        g.fill(&r, rgb(hover_fill).0, None, rows.radius);
                    }
                    if let Some(t) = thumb {
                        g.fill(&t, rgb(p.scroll_thumb).0, None, corners::cap(rows.radius, rows.thumb_w));
                    }
                }
            }
            // One row: icon, then its text, over the hover fill drawn above.
            let row = |i: usize, icon: HICON, img: Option<&logo::Img>, borrowed: bool, label: &str| {
                let r = rows.rect(view, i, c.right);
                row_icon(hdc, &rows, &r, icon, img, borrowed);
                let mut tr =
                    RECT { left: r.left + rows.text_x, top: r.top, right: r.right - rows.icon_x, bottom: r.bottom };
                text(hdc, label, &mut tr, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            };
            if !is_list(&s) {
                let items = s.pins.get(pin).map_or(&[][..], |p| &p.items[..]);
                for (i, it) in items.iter().enumerate().skip(shown.start).take(shown.len()) {
                    // The shell image stands in only for an item whose file icon failed.
                    let img = s.popup_imgs.get(i).and_then(|x| x.as_ref()).filter(|_| it.icon.is_invalid());
                    row(i, it.icon, img.map(|x| &**x), false, &it.label);
                }
            } else {
                // Listed grids, pins and windows in row order; each row is (icon, image, text).
                for (i, listed) in popup_more::listed(&s).enumerate().skip(shown.start).take(shown.len()) {
                    let (icon, img, label) = popup_more::face(&s, listed);
                    // The bar's image may be a different size; use the copy scaled when the popup opened.
                    let scaled = s.popup_imgs.get(i).and_then(|x| x.as_deref());
                    row(i, icon, scaled.or(img), matches!(listed, popup_more::Row::Grid(_)), label);
                }
            }
            // Last, over the rows and thumb. The alpha path draws it into the frame instead.
            look.outline.draw(hdc, &c, rgb(p.border), frame.alpha());
            SelectObject(hdc, old);
        });
    }
    surface::end(frame, hdc_win);
    let _ = EndPaint(hwnd, &ps);
}

/// The icon of the row at `r`: its image, else `icon` scaled once into the draw cache. A
/// `borrowed` icon (the grids' shared folder icon, destroyed on reload) is drawn directly, so
/// the resident cache never holds it.
///
/// # Safety
///
/// `hdc` must be a live GDI device context and `icon` a live or invalid `HICON`.
unsafe fn row_icon(hdc: HDC, rows: &popup_rows::Rows, r: &RECT, icon: HICON, img: Option<&logo::Img>, borrowed: bool) {
    let (x, y) = (r.left + rows.icon_x, r.top + (rows.row - rows.icon) / 2);
    match img {
        Some(img) => logo::draw(hdc, img, x, y),
        None if borrowed && !icon.is_invalid() => {
            let _ = DrawIconEx(hdc, x, y, icon, rows.icon, rows.icon, 0, None, DI_NORMAL);
        }
        None if borrowed => {}
        None => draw_icon(hdc, icon, r, rows.icon, Some(rows.icon_x)),
    }
}

#[cfg(test)]
#[path = "popup_paint_tests.rs"]
mod tests;
