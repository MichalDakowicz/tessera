//! Start home view painting (see `start_home`): the section headers and the "Show all" action,
//! the pinned tiles, the recent file rows and the All list, and the scroll thumb. Rounded fills
//! first through the pass's GDI+ graphics (`fills`), text and icons over them (`paint`). Only
//! what is on screen is drawn, and nothing allocates. The bands painted afterwards cover what
//! scrolls under them.

use super::start_home::{selectable, Home, Line, Slot};
use super::start_tile_face::Face;
use super::start_tiles::{fit_ring, item, rfill};
use super::*;
use crate::popover::{corners, Px};

const EMPTY_PINS: &str = "Pin items with a Start menu grid in tessera settings";
const EMPTY_RECENT: &str = "Files you open show up here";
const MORE: [&str; 2] = ["Show all", "Show less"];
/// Chevron right ("Show all") and up ("Show less").
const CHEVRON: [&str; 2] = ["\u{E76C}", "\u{E70E}"];

/// The action's padding on each side, and the gap between its label and chevron.
fn more_pad(item_pad: i32) -> i32 {
    item_pad * 2
}

fn chevron_gap(chevron: i32) -> i32 {
    chevron * 3 / 4
}

/// Widths of the "Show all" and "Show less" buttons in `caption` with `chevron`'s glyphs.
pub(super) unsafe fn more_widths(p: &Px, caption: HFONT, chevron: HFONT) -> [i32; 2] {
    let w = |i: usize| {
        let label = wins::text_px(caption, MORE[i]) + chevron_gap(p.chevron) + wins::text_px(chevron, CHEVRON[i]);
        label + more_pad(p.item_pad) * 2
    };
    [w(0), w(1)]
}

/// The scroll thumb's rectangle, when the content scrolls. It keeps clear of an outline
/// covering `line` px of the client's edge.
fn thumb_rect(h: &Home, scroll: i32, line: i32) -> Option<RECT> {
    let m = &h.m;
    let track = (h.view_top + m.thumb_inset, h.view_bottom - m.thumb_inset);
    let (top, bottom) = start_scroll::thumb(
        scroll,
        h.max_scroll(),
        h.view_bottom - h.view_top,
        h.bottom - h.view_top,
        track,
        m.tile_h / 4,
    )?;
    let right = h.view_right() - m.thumb_inset.max(line);
    Some(RECT { left: right - m.thumb_w, top, right, bottom })
}

/// Item fills on screen: pressed under a press in the content, hover under the mouse and on the
/// selection, the focus ring once the keyboard moved it (`Start::keyed`); then the thumb, inside
/// the `line` px outline.
pub(super) unsafe fn fills(
    g: &mut Option<logo::Round>,
    mem: HDC,
    h: &Home,
    scroll: i32,
    st: &Start,
    sel: Option<usize>,
    line: i32,
) {
    let k = &st.look.st.c;
    let pressing = st.press == Some(Press::Content);
    let shown = h.visible(scroll);
    // The selected item last, so no neighbour's fill covers its ring.
    let last = sel.filter(|i| shown.contains(i));
    for i in shown.filter(|&i| sel != Some(i)).chain(last) {
        let Some(slot) = h.slot(i).filter(|&s| selectable(Some(s), &st.all)) else { continue };
        let (hot, selected) = (st.hover == Some(i), sel == Some(i));
        let colour = if hot && pressing {
            Some(k.pressed)
        } else if hot || selected {
            Some(k.hover)
        } else {
            None
        };
        let ring = (selected && st.keyed).then(|| (rgb(k.focus_outer), rgb(k.surface)));
        let r = h.rect(slot, scroll);
        let r = if ring.is_some() { fit_ring(r, h.view_top, h.view_bottom, &h.m) } else { r };
        item(g, mem, &r, colour.map(rgb), ring, &h.m);
    }
    if let Some(r) = thumb_rect(h, scroll, line) {
        rfill(g, mem, &r, rgb(k.scroll_thumb), None, corners::cap(h.m.radius, h.m.thumb_w));
    }
}

/// Headers, the action, tiles, recent rows and All lines on screen, over their fills.
pub(super) unsafe fn paint(mem: HDC, h: &Home, scroll: i32, s: &State, st: &Start, fallback: HFONT) {
    let (look, k, m) = (&st.look, &st.look.st.c, &h.m);
    let flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX;
    SelectObject(mem, pick(look.fonts.strong, fallback).into());
    SetTextColor(mem, rgb(k.text));
    for (head, title, shown) in
        [(h.pin_head, "Pinned", true), (h.rec_head, "Recommended", h.rec_on), (h.all_head, "All", true)]
    {
        if shown {
            text(mem, title, &mut h.header(head, scroll), flags | DT_END_ELLIPSIS);
        }
    }
    for j in h.shown_in(scroll, 3) {
        if let Some(Line::Letter(c)) = st.all.get(j) {
            let r = h.rect(Slot::Line(j), scroll);
            let mut buf = [0u8; 4];
            text(mem, c.encode_utf8(&mut buf), &mut RECT { left: r.left + m.row_pad, ..r }, flags);
        }
    }
    if h.more {
        let i = usize::from(h.expanded);
        let r = h.rect(Slot::More, scroll);
        let right = h.more_text_right();
        SelectObject(mem, pick(look.fonts.chevron, fallback).into());
        let mut cr = RECT { left: r.left, right, ..r };
        text(mem, CHEVRON[i], &mut cr, flags | DT_RIGHT);
        let cw = extent(mem, CHEVRON[i]);
        SelectObject(mem, pick(look.fonts.caption, fallback).into());
        let mut lr = RECT { left: r.left, right: right - cw - chevron_gap(m.chevron), ..r };
        text(mem, MORE[i], &mut lr, flags | DT_RIGHT);
    }
    SelectObject(mem, pick(look.fonts.caption, fallback).into());
    tiles(mem, h, scroll, s, st);
    recent(mem, h, scroll, st);
    for j in h.shown_in(scroll, 3) {
        let Some(&Line::App(a)) = st.all.get(j) else { continue };
        let (r, app) = (h.rect(Slot::Line(j), scroll), &st.index[a]);
        if let Some(icon) = start_icons::row_icon(st, &app.path, m.list_icon) {
            icon.draw(mem, &r, m.list_icon, m.row_pad);
        }
        let mut tr = RECT { left: r.left + m.row_pad * 2 + m.list_icon, right: r.right - m.row_pad, ..r };
        text(mem, &app.name, &mut tr, flags | DT_END_ELLIPSIS);
    }
}

/// The pinned tiles on screen (icon over a two-line caption), or a hint when nothing is pinned.
unsafe fn tiles(mem: HDC, h: &Home, scroll: i32, s: &State, st: &Start) {
    let (k, m) = (&st.look.st.c, &h.m);
    if h.pins == 0 {
        let top = h.grid - scroll;
        let mut r = RECT { left: m.header_x, top, right: h.view_right() - m.x, bottom: top + m.tile_h };
        SetTextColor(mem, rgb(k.text_secondary));
        text(mem, EMPTY_PINS, &mut r, DT_WORDBREAK | DT_NOPREFIX);
        return;
    }
    SetTextColor(mem, rgb(k.text));
    let shown = h.shown_in(scroll, 1);
    let px = m.tile_icon;
    for (i, t) in shown.clone().zip(s.start_tiles.get(shown).unwrap_or_default()) {
        let r = h.rect(Slot::Tile(i), scroll);
        let icon_r = tile_icon_rect(&r, m);
        // Looked up from the live tile, so a reload since cannot mismatch them. The tile cache
        // is never trimmed while Start is open, and the loader moves a shell-less tile's scaled
        // pin icon into it.
        match start_tile_face::of(st, t, px) {
            Face::Shell(icon) => icon.draw(mem, &icon_r, px, 0),
            Face::Pin => draw_icon(mem, t.icon, &icon_r, px, None),
            // Filled under the text pass (see `start_tile_face::placeholders`).
            Face::Placeholder => {}
        }
        let flags = DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS | DT_NOPREFIX;
        text(mem, &t.label, &mut tile_label_rect(&r, m), flags);
    }
}

/// The recent file rows on screen (icon, then name over when it was opened), or a hint once
/// the scan found none. Nothing when Windows hides recent files.
unsafe fn recent(mem: HDC, h: &Home, scroll: i32, st: &Start) {
    let (k, m) = (&st.look.st.c, &h.m);
    if h.recent == 0 {
        if st.recent_ready && h.rec_on {
            let top = h.rec - scroll;
            let mut r = RECT { left: m.header_x, top, right: h.view_right() - m.x, bottom: top + m.row };
            SetTextColor(mem, rgb(k.text_secondary));
            text(mem, EMPTY_RECENT, &mut r, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX);
        }
        return;
    }
    let (px, lh) = (m.row_icon, st.look.caption_h);
    for i in h.shown_in(scroll, 2) {
        let Some(f) = st.recent.get(i) else { continue };
        let r = h.rect(Slot::Recent(i), scroll);
        // Made on the scan thread; painting only blends it.
        if let Some(icon) = &f.icon {
            icon.draw(mem, &r, px, m.row_pad);
        }
        // Name and time stacked and centred on the icon.
        let y = r.top + (r.bottom - r.top - lh * 2) / 2;
        let mut nr = RECT { left: r.left + m.row_pad * 2 + px, top: y, right: r.right - m.row_pad, bottom: y + lh };
        SetTextColor(mem, rgb(k.text));
        text(mem, &f.name, &mut nr, DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
        let mut wr = RECT { top: y + lh, bottom: y + lh * 2, ..nr };
        SetTextColor(mem, rgb(k.text_secondary));
        text(mem, &f.when, &mut wr, DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
    }
}

/// Width of `s` in the DC's font, in px, through a stack buffer.
unsafe fn extent(hdc: HDC, s: &str) -> i32 {
    let mut buf = [0u16; 8];
    let mut n = 0;
    for u in s.encode_utf16().take(buf.len()) {
        buf[n] = u;
        n += 1;
    }
    let mut size = SIZE::default();
    let _ = GetTextExtentPoint32W(hdc, &buf[..n], &mut size);
    size.cx
}

#[cfg(test)]
#[path = "start_square_tests.rs"]
mod square_tests;
