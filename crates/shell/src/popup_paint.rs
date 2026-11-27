//! Popup painting: group items, or the window list and overflow rows.

use super::*;

pub(crate) unsafe fn paint_popup(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let c = client_rect(hwnd);
    let spec = STATE.with(|s| material::spec(&s.borrow(), false));
    let frame = surface::begin(surface::Slot::Popup, hdc, c.right, c.bottom, spec);
    let hdc_win = hdc;
    let hdc = frame.mem;
    // Nothing to draw (the popup state is already gone): leave the window as it is.
    if STATE.with(|s| s.borrow().popup.is_none()) {
        surface::cancel(frame);
        let _ = EndPaint(hwnd, &ps);
        return;
    }
    for pass in 0..frame.passes() {
        frame.select(pass);
        STATE.with(|s| {
            let s = s.borrow();
            let Some((pin, hover)) = s.popup else { return };
            let p = s.pal;
            let (bg, fg, hov) = (frame.bg(pass, rgb(p.menu_bg)), rgb(p.menu_text), rgb(p.menu_hover));
            fill(hdc, &c, bg);
            let old = SelectObject(hdc, if frame.alpha() { s.font_aa } else { s.font }.into());
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, fg);
            let row = popup_row(&s);
            let px = popup_icon_px(&s);
            let pad = sc(&s, 4);
            let text_x = sc(&s, 10) + px + sc(&s, 10);
            if popup_len(&s, pin) == 0 {
                let mut r = c;
                text(
                    hdc,
                    "Empty group. Add items in tessera settings.",
                    &mut r,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
            }
            let view = s.popup_view;
            let shown = view.rows(popup_len(&s, pin));
            let row_rect = |i: usize| {
                let top = view.y(i, pad, row);
                RECT { left: pad, top, right: c.right - pad, bottom: top + row }
            };
            if !is_list(&s) {
                let items = s.pins.get(pin).map_or(&[][..], |p| &p.items[..]);
                for (i, it) in items.iter().enumerate().skip(shown.start).take(shown.len()) {
                    let r = row_rect(i);
                    if hover == Some(i) {
                        fill(hdc, &r, hov);
                    }
                    match s.popup_imgs.get(i).and_then(|x| x.as_ref()) {
                        Some(img) if it.icon.is_invalid() => {
                            logo::draw(hdc, img, r.left + sc(&s, 10), r.top + (r.bottom - r.top - px) / 2)
                        }
                        _ => draw_icon(hdc, it.icon, &r, px, Some(sc(&s, 10))),
                    }
                    let mut tr =
                        RECT { left: r.left + text_x, top: r.top, right: r.right - sc(&s, 8), bottom: r.bottom };
                    text(hdc, &it.label, &mut tr, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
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
                    let r = row_rect(i);
                    if hover == Some(i) {
                        fill(hdc, &r, hov);
                    }
                    // The bar's image may be a different size; use the copy scaled when the popup opened.
                    match s.popup_imgs.get(i).and_then(|x| x.as_ref()).or(img) {
                        Some(img) => logo::draw(hdc, img, r.left + sc(&s, 10), r.top + (r.bottom - r.top - px) / 2),
                        None => draw_icon(hdc, icon, &r, px, Some(sc(&s, 10))),
                    }
                    let mut tr =
                        RECT { left: r.left + text_x, top: r.top, right: r.right - sc(&s, 8), bottom: r.bottom };
                    text(hdc, label, &mut tr, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                }
            }
            SelectObject(hdc, old);
        });
    }
    surface::end(frame, hdc_win);
    let _ = EndPaint(hwnd, &ps);
}
