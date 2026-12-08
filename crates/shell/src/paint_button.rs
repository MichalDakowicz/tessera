//! What GDI draws on one bar button: its icon, logo, glyph or clock, and its title. The paint
//! loop runs this between the GDI+ plate and pill of the button.

use super::*;

/// Where one button draws. `r` is the button, narrowed to the front card by a classic stack;
/// `face` the button inset across the bar; `front` the plate a title stays inside; `ir` the
/// rect its icon centres in.
pub(crate) struct Spot {
    pub r: RECT,
    pub face: RECT,
    pub front: RECT,
    pub ir: RECT,
}

/// Per-pass values shared by every button: the minute shown, whether the pass is the alpha
/// path's, and the clock lines laid out once for both passes.
pub(crate) struct Pass<'a> {
    pub now: &'a SYSTEMTIME,
    pub alpha: bool,
    pub clock_lines: &'a mut Option<Vec<String>>,
}

/// Draw the content of button `b` at `at`.
///
/// # Safety
///
/// `dc` is the pass DC with its bitmap, the bar font, text colour and transparent background
/// selected, and no GDI+ graphics drawing on it for the call.
pub(crate) unsafe fn content(dc: HDC, s: &State, b: &Btn, g: &Groups, at: &Spot, pass: &mut Pass) {
    let horiz = is_horizontal(s.cfg.taskbar.position);
    let (face, ir) = (at.face, at.ir);
    let centred = |px: i32, r: &RECT| (r.left + (r.right - r.left - px) / 2, r.top + (r.bottom - r.top - px) / 2);
    match b.kind {
        Kind::Start => {
            if let Some(l) = &s.start_logo {
                logo::draw(dc, l, (face.left + face.right - l.px) / 2, (face.top + face.bottom - l.px) / 2);
            }
        }
        Kind::Pin(i) => {
            let p = &s.pins[i];
            if let Some(img) = &p.img {
                let (x, y) = centred(img.px, &ir);
                logo::draw(dc, img, x, y);
            } else if p.icon.is_invalid() && !b.label {
                let mut r = at.r;
                text(dc, &p.label, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            } else {
                draw_icon(dc, p.icon, &ir, icon_px(s), None);
            }
        }
        Kind::Win(_) => {
            let first = &s.wins[g.of_kind(b.kind)[0]];
            match &first.img {
                Some(img) => {
                    let (x, y) = centred(img.px, &ir);
                    logo::draw(dc, img, x, y);
                }
                None => draw_icon(dc, first.icon, &ir, icon_px(s), None),
            }
        }
        Kind::Overflow => labels::draw_overflow(dc, &face),
        Kind::Grid(_) => {
            if let Some(icon) = &s.grid_icon {
                icon.draw(dc, &ir, icon_px(s));
            }
        }
        Kind::Status(item) => status_font::draw(dc, item, &s.status, &s.status_font, &face),
        Kind::Clock => {
            let pad = sc(s, if horiz { 10 } else { 3 });
            clock::draw(dc, &at.r, pass.now, &s.cfg, horiz, pad, pass.clock_lines);
        }
    }
    if let Some(j) = labels::title_win(&s.wins, s.active, b.kind, g).filter(|_| b.label) {
        labels::draw_title(dc, s, &at.r, &at.front, horiz, &s.wins[j].title, pass.alpha);
    }
}
