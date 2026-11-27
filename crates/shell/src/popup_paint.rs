//! Popup painting: group items, or the window list and overflow rows, in the open popup's
//! resolved popover style (flyout fill, rounded hover and pressed rows, Body text, scroll thumb).

use super::*;

pub(crate) unsafe fn paint_popup(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let c = client_rect(hwnd);
    let spec = STATE.with(|s| {
        let s = s.borrow();
        match s.popup_look.as_ref() {
            Some(l) => material::popover_spec(&s, &l.st, l.framed),
            None => material::spec(&s, false),
        }
    });
    let frame = surface::begin(surface::Slot::Popup, hdc, c.right, c.bottom, spec);
    let hdc_win = hdc;
    let hdc = frame.mem;
    // Nothing to draw (the popup state is already gone): leave the window as it is.
    if STATE.with(|s| s.borrow().popup.is_none() || s.borrow().popup_look.is_none()) {
        surface::cancel(frame);
        let _ = EndPaint(hwnd, &ps);
        return;
    }
    for pass in 0..frame.passes() {
        frame.select(pass);
        STATE.with(|s| {
            let s = s.borrow();
            let (Some((pin, hover)), Some(look)) = (s.popup, s.popup_look.as_ref()) else { return };
            let (p, rows) = (&look.st.c, look.rows);
            fill(hdc, &c, frame.bg(pass, rgb(p.flyout)));
            // The style's fonts, or the bar's font if GDI could not make them.
            let bar_font = if frame.alpha() { s.font_aa } else { s.font };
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
            let hover_fill = if s.popup_down { p.flyout_pressed } else { p.flyout_hover };
            // One GDI+ graphics, path and brush for this pass's rounded fills, made on the first.
            let mut round: Option<logo::Round> = None;
            let mut round_fill = |r: &RECT, col: u32, radius: i32| {
                if round.is_none() {
                    round = logo::Round::new(hdc);
                }
                if let Some(g) = round.as_mut() {
                    g.fill(r, rgb(col).0, None, radius);
                }
            };
            // One row: rounded hover or pressed fill, icon, then its text.
            let mut row = |i: usize, icon: HICON, img: Option<&logo::Img>, label: &str| {
                let r = rows.rect(view, i, c.right);
                if hover == Some(i) {
                    round_fill(&r, hover_fill, rows.radius);
                }
                match img {
                    Some(img) => logo::draw(hdc, img, r.left + rows.icon_x, r.top + (rows.row - rows.icon) / 2),
                    None => draw_icon(hdc, icon, &r, rows.icon, Some(rows.icon_x)),
                }
                let mut tr =
                    RECT { left: r.left + rows.text_x, top: r.top, right: r.right - rows.icon_x, bottom: r.bottom };
                text(hdc, label, &mut tr, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            };
            if !is_list(&s) {
                let items = s.pins.get(pin).map_or(&[][..], |p| &p.items[..]);
                for (i, it) in items.iter().enumerate().skip(shown.start).take(shown.len()) {
                    // The shell image stands in only for an item whose file icon failed.
                    let img = s.popup_imgs.get(i).and_then(|x| x.as_ref()).filter(|_| it.icon.is_invalid());
                    row(i, it.icon, img, &it.label);
                }
            } else {
                // Overflow pins first, then windows; each row is (icon, image, text).
                let empty = String::new();
                // A row whose pin or window is gone stays as a blank row, so indices keep matching.
                let pins = s.popup_pins.iter().map(|&i| {
                    s.pins.get(i).map_or((HICON::default(), None, &empty), |p| (p.icon, p.img.as_ref(), &p.label))
                });
                let wins = s.popup_wins.iter().map(|h| s.wins.iter().find(|w| w.hwnd == *h));
                let wins =
                    wins.map(|w| w.map_or((HICON::default(), None, &empty), |w| (w.icon, w.img.as_ref(), &w.title)));
                for (i, (icon, img, label)) in pins.chain(wins).enumerate().skip(shown.start).take(shown.len()) {
                    // The bar's image may be a different size; use the copy scaled when the popup opened.
                    row(i, icon, s.popup_imgs.get(i).and_then(|x| x.as_ref()).or(img), label);
                }
            }
            if let Some(t) = rows.thumb(view, len, c.right, c.bottom) {
                round_fill(&t, p.scroll_thumb, rows.thumb_w / 2);
            }
            SelectObject(hdc, old);
        });
    }
    surface::end(frame, hdc_win);
    let _ = EndPaint(hwnd, &ps);
}
