//! Bar metrics and button layout.

use super::*;

pub(crate) fn sc(s: &State, px: i32) -> i32 {
    px * s.dpi as i32 / 96
}

pub(crate) fn is_horizontal(e: Edge) -> bool {
    matches!(e, Edge::Top | Edge::Bottom)
}

pub(crate) fn cell_size(s: &State) -> i32 {
    sc(s, s.cfg.taskbar.icon_size as i32 + 16)
}

pub(crate) fn icon_px(s: &State) -> i32 {
    sc(s, 24)
}

pub(crate) fn layout(c: &RECT, s: &State) -> Vec<Btn> {
    let horiz = is_horizontal(s.cfg.taskbar.position);
    let thick = cell_size(s);
    let bw = sc(s, 40);
    let gap = sc(s, 4);
    let pad = sc(s, 12);
    let mk = |pos: i32, len: i32| {
        if horiz {
            RECT { left: pos, top: 0, right: pos + len, bottom: c.bottom }
        } else {
            RECT { left: 0, top: pos, right: c.right, bottom: pos + len }
        }
    };
    let wins = groups(s);
    let n = 1 + s.pins.len() + wins.len();
    let len = n as i32 * bw + (n as i32 - 1) * gap;
    let clock_len = if horiz { sc(s, 100) } else { thick };
    let total = if horiz { c.right } else { c.bottom };
    let clock_pos = total - clock_len;
    // Left anchors the group at the start of the bar (the default); Center is the Windows 11 look.
    let mut pos = pad;
    if horiz && s.cfg.taskbar.start_button == Anchor::Center {
        pos = ((total - len) / 2).min(clock_pos - len - pad).max(pad);
    }
    let mut v = vec![Btn { r: mk(pos, bw), kind: Kind::Start }];
    pos += bw + gap;
    for i in 0..s.pins.len() {
        v.push(Btn { r: mk(pos, bw), kind: Kind::Pin(i) });
        pos += bw + gap;
    }
    for i in 0..wins.len() {
        v.push(Btn { r: mk(pos, bw), kind: Kind::Win(i) });
        pos += bw + gap;
    }
    v.push(Btn { r: mk(clock_pos, clock_len), kind: Kind::Clock });
    v
}

pub(crate) unsafe fn client_rect(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    let _ = GetClientRect(hwnd, &mut r);
    r
}
