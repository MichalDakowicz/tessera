//! Offscreen paint of bar buttons at 125 %, checked against pixels measured on a Windows 11
//! dark taskbar.

use super::render_fixture::*;
use super::*;
use tessera_core::ButtonStyle;

#[test]
fn focused_group_matches_the_windows_11_capture() {
    let _bar = install(ButtonStyle::Windows, Edge::Bottom, 2, true, PLAIN);
    let (b, at) = render(Edge::Bottom, "focused-group");
    // The capture's plate: 50 px of the 55 px button, rows 5..=54 of a 60 px bar.
    let (l, r) = (b.left + 2, b.right - 3);
    let cx = (l + r) / 2;
    assert_eq!(at(l + 3, 30), 0x292929, "front plate");
    assert_eq!(at(cx, 5), 0x383838, "top highlight");
    assert_eq!(at(l, 30), 0x2F2F2F, "side edge");
    assert_eq!(at(cx - 18, 54), 0x2F2F2F, "bottom edge");
    assert_eq!(at(l - 1, 30), BG);
    // Front plate ends 6 px early, a 2 px cut, then the plate behind.
    assert_eq!(at(r - 7, 30), 0x2F2F2F, "front right edge");
    assert_eq!((at(r - 6, 30), at(r - 5, 30)), (BG, BG), "cut");
    assert_eq!(at(r - 3, 30), 0x292929, "back plate");
    assert_eq!(at(r - 1, 30), 0x2F2F2F, "back right edge");
    // 20 x 4 px accent pill centred on the whole plate, 1 px above its bottom edge.
    // The capture's pill is solid over 16 px on its first and last rows and 18 px between.
    for y in 50..54 {
        let w = if y == 50 || y == 53 { 8 } else { 9 };
        assert_eq!((at(cx - w, y), at(cx, y), at(cx + w - 1, y)), (0x4CC2FF, 0x4CC2FF, 0x4CC2FF), "pill row {y}");
    }
    assert_eq!((at(cx, 49), at(cx - 12, 51), at(cx + 12, 51)), (0x292929, 0x292929, 0x292929));
}

#[test]
fn running_app_has_no_plate_and_a_short_grey_pill() {
    let _bar = install(ButtonStyle::Windows, Edge::Bottom, 1, false, PLAIN);
    let (b, at) = render(Edge::Bottom, "running");
    let cx = (b.left + b.right) / 2;
    assert_eq!((at(b.left + 8, 30), at(cx, 5)), (BG, BG));
    assert_eq!((at(cx - 3, 51), at(cx + 2, 52)), (0x8E8E8E, 0x8E8E8E));
    assert_eq!((at(cx - 7, 51), at(cx + 7, 51), at(cx, 49)), (BG, BG, BG));
}

#[test]
fn pinned_app_with_no_windows_has_no_plate_or_pill() {
    let _bar = install(ButtonStyle::Windows, Edge::Bottom, 0, false, PLAIN);
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.pins.push(Pin {
            label: "File Explorer".into(),
            target: None,
            exe: "explorer.exe".into(),
            icon: explorer_icon(),
            img: None,
            aumid: None,
            local: None,
            synced: false,
            items: Vec::new(),
            contents: false,
        });
        s.invalidate_layout();
    });
    let (b, at) = render(Edge::Bottom, "pinned");
    let cx = (b.left + b.right) / 2;
    assert_eq!((at(b.left + 8, 30), at(cx, 5)), (BG, BG));
    assert!((46..56).all(|y| at(cx, y) == BG), "no pill");
}

#[test]
fn hover_lightens_and_press_darkens_the_plate() {
    for (pressed, colour) in [(false, 0x2D2D2D), (true, 0x242424)] {
        let _bar = install(ButtonStyle::Windows, Edge::Bottom, 1, true, PLAIN);
        let k = with_bar_layout(client(Edge::Bottom), |_, l| {
            l.buttons.iter().find(|b| matches!(b.kind, Kind::Win(_))).unwrap().kind
        });
        STATE.with(|s| s.borrow_mut().pointer = pointer::Pointer { hover: Some(k), pressed: pressed.then_some(k) });
        let (b, at) = render(Edge::Bottom, if pressed { "pressed" } else { "hover" });
        assert_eq!(at(b.left + 8, 30), colour);
        // The single window has no stack.
        assert_eq!(at(b.right - 8, 30), colour);
    }
}

#[test]
fn side_bars_put_the_pill_on_the_screen_edge_side() {
    for (edge, outer) in [(Edge::Left, true), (Edge::Right, false)] {
        let _bar = install(ButtonStyle::Windows, edge, 1, true, PLAIN);
        let (b, at) = render(edge, if outer { "left" } else { "right" });
        let cy = (b.top + b.bottom) / 2;
        // The middle column of the 4 px pill, 1 px off the 50 px plate.
        let x = if outer { b.left + 7 } else { b.right - 8 };
        assert_eq!((at(x, cy), at(x, cy - 9), at(x, cy + 8)), (0x4CC2FF, 0x4CC2FF, 0x4CC2FF), "{edge:?}");
    }
}

#[test]
fn classic_keeps_its_face_and_long_bar() {
    let _bar = install(ButtonStyle::Classic, Edge::Bottom, 1, true, PLAIN);
    let (b, at) = render(Edge::Bottom, "classic");
    // Classic faces span the button width, inset 5 px across the bar only.
    assert_eq!(at(b.left + 2, 30), 0x282828);
    let p = STATE.with(|s| s.borrow().pal);
    let cx = (b.left + b.right) / 2;
    assert!((40..56).any(|y| at(cx, y) == p.indicator_active));
}

/// The line along the bar's inner edge: Windows 11's #404040 on the dark bar and its light
/// counterpart in the Windows look, the palette's edge colour in the classic one.
#[test]
fn bar_line_matches_windows_11_in_the_windows_look() {
    let line = |style: ButtonStyle, edge: Edge, light: bool| {
        let _bar = install(style, edge, 1, true, PLAIN);
        if light {
            configure(|c| c.theme.mode = tessera_core::ThemeMode::Light);
        }
        let c = client(edge);
        let s = shoot(c, "line");
        let (x, y) = match edge {
            Edge::Bottom => (c.right - 2, 0),
            Edge::Top => (c.right - 2, c.bottom - 1),
            Edge::Left => (c.right - 1, c.bottom - 2),
            Edge::Right => (0, c.bottom - 2),
        };
        // One pixel further in is the bar.
        let inner = match edge {
            Edge::Bottom => s.rgb(x, y + 1),
            Edge::Top => s.rgb(x, y - 1),
            Edge::Left => s.rgb(x - 1, y),
            Edge::Right => s.rgb(x + 1, y),
        };
        (s.rgb(x, y), inner)
    };
    for edge in [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right] {
        assert_eq!(line(ButtonStyle::Windows, edge, false), (0x404040, BG), "{edge:?}");
    }
    assert_eq!(line(ButtonStyle::Windows, Edge::Bottom, true), (0xBFBFBF, 0xF0F0F0));
    assert_eq!(line(ButtonStyle::Classic, Edge::Bottom, false), (0x2D2D2D, BG));
}
