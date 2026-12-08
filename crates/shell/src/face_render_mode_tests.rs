//! Offscreen paint of the Windows button look on the translucent (dual-pass alpha) path, on
//! light and white bars, and with window titles.

use super::render_fixture::*;
use super::*;
use tessera_core::{ButtonStyle, Labels, ThemeMode};

/// Ink brighter than any plate colour on a dark bar: title text.
fn bright(c: u32) -> bool {
    [16, 8, 0].iter().any(|s| (c >> s) & 0xFF > 0x50)
}

fn first_kind() -> Kind {
    with_bar_layout(client(Edge::Bottom), |_, l| {
        l.buttons.iter().find(|b| matches!(b.kind, Kind::Win(_))).unwrap().kind
    })
}

#[test]
fn translucent_bar_keeps_plates_and_pill_opaque() {
    let _bar = install(ButtonStyle::Windows, Edge::Bottom, 2, true, PLAIN);
    configure(|c| c.theme.opacity = 50);
    let s = shoot(client(Edge::Bottom), "translucent");
    let (l, r) = (s.b.left + 2, s.b.right - 3);
    let cx = (l + r) / 2;
    assert_eq!(s.argb(l + 3, 30), 0xFF29_2929, "front plate");
    assert_eq!(s.argb(cx, 5), 0xFF38_3838, "top highlight");
    assert_eq!(s.argb(l, 30), 0xFF2F_2F2F, "side edge");
    assert_eq!(s.argb(r - 3, 30), 0xFF29_2929, "back plate");
    assert_eq!(s.argb(cx, 51), 0xFF4C_C2FF, "pill");
    // The bar, and the cut between the plates, show it at half opacity.
    assert_eq!(s.argb(l - 1, 30) >> 24, 128, "bar");
    assert_eq!(s.argb(r - 6, 30) >> 24, 128, "cut");
}

#[test]
fn light_bar_whitens_the_plate_and_darkens_the_outline() {
    let _bar = install(ButtonStyle::Windows, Edge::Bottom, 2, true, PLAIN);
    configure(|c| c.theme.mode = ThemeMode::Light);
    let s = shoot(client(Edge::Bottom), "light");
    let (l, r) = (s.b.left + 2, s.b.right - 3);
    let cx = (l + r) / 2;
    assert_eq!(s.rgb(l + 3, 30), 0xFBFBFB, "front plate");
    assert_eq!(s.rgb(cx, 5), 0xE4E4E4, "top highlight");
    assert_eq!(s.rgb(l, 30), 0xDADADA, "side edge");
    assert_eq!((s.rgb(l - 1, 30), s.rgb(r - 6, 30)), (0xF0F0F0, 0xF0F0F0), "bar and cut");
    assert_eq!(s.rgb(cx, 51), 0x0067C0, "pill");
}

#[test]
fn white_bar_shows_focus_hover_and_press_apart() {
    let mut seen = Vec::new();
    for (name, hover, pressed) in
        [("white-focused", false, false), ("white-hover", true, false), ("white-pressed", true, true)]
    {
        let _bar = install(ButtonStyle::Windows, Edge::Bottom, 1, true, PLAIN);
        configure(|c| {
            c.theme.mode = ThemeMode::Light;
            c.theme.background = Some("#FFFFFF".into());
        });
        let k = first_kind();
        STATE.with(|s| {
            s.borrow_mut().pointer = pointer::Pointer { hover: hover.then_some(k), pressed: pressed.then_some(k) }
        });
        let s = shoot(client(Edge::Bottom), name);
        assert_eq!(s.rgb(s.b.left, 30), 0xFFFFFF, "{name}: bar");
        seen.push(s.rgb(s.b.left + 8, 30));
    }
    assert_eq!(seen, [0xF2F2F2, 0xECECEC, 0xF7F7F7]);
}

#[test]
fn titled_button_draws_its_title_on_the_plate() {
    let _bar = install(ButtonStyle::Windows, Edge::Bottom, 1, true, PLAIN);
    configure(|c| c.taskbar.labels = Labels::Titles);
    let s = shoot(client_len(Edge::Bottom, 400), "titled");
    let m = face_geom::metrics(120);
    let plate = face_geom::plate(s.b, &m, true);
    assert!(plate.right - plate.left > 100, "titled width {plate:?}");
    assert_eq!(s.rgb(plate.left + 3, 30), 0x292929, "plate under the icon cell");
    // "Window 0" in white after the 55 px icon cell.
    let ink = (s.b.left + 55..plate.right - 1)
        .flat_map(|x| (plate.top + 3..plate.bottom - 6).map(move |y| (x, y)))
        .filter(|&(x, y)| bright(s.rgb(x, y)))
        .count();
    assert!(ink > 30, "title ink {ink}");
}

#[test]
fn long_titles_stop_inside_the_front_plate() {
    // One title cut with an ellipsis, and one a side-bar button is sized to fit, which the
    // button's end margin alone would let run into the stack's gap.
    let long = "A window title far longer than any button could ever show";
    for title in [long, "Notes HHHH"] {
        for dpi in [120, 192] {
            for edge in [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right] {
                // Top and bottom bars give titled buttons the full width, so only a long
                // title reaches the end there.
                let reaches_end = title == long || !is_horizontal(edge);
                long_title(dpi, edge, title, reaches_end);
            }
        }
    }
}

/// A stacked group titled `title` at `dpi` on `edge`: no ink from the front plate's far
/// border, over the cut, to the end of the plate behind, and ink up to it when it `reaches_end`.
fn long_title(dpi: u32, edge: Edge, title: &str, reaches_end: bool) {
    let horiz = is_horizontal(edge);
    let _bar = install(ButtonStyle::Windows, edge, 2, true, PLAIN);
    STATE.with(|s| {
        for w in &mut s.borrow_mut().wins {
            w.title = title.into();
        }
    });
    configure_at(dpi, |c| c.taskbar.labels = Labels::Titles);
    let name = format!("title-{edge:?}-{dpi}-{}", title.len()).to_lowercase();
    let s = shoot(client_len(edge, 640), &name);
    let m = face_geom::metrics(dpi);
    let st = face_geom::stack(face_geom::plate(s.b, &m, horiz), &m, horiz);
    let (f, back) = (st.front, st.back);
    let c = tessera_core::button_colours(&STATE.with(|s| s.borrow().pal));
    // (along, across) to (x, y).
    let at = |a: i32, b: i32| if horiz { s.rgb(a, b) } else { s.rgb(b, a) };
    // Across the bar, the middle 20 DIP where the title runs, clear of the rounded corners.
    let mid = if horiz { (f.top + f.bottom) / 2 } else { (f.left + f.right) / 2 };
    let half = 10 * dpi as i32 / 96;
    let (end, back_end) = if horiz { (f.right, back.right) } else { (f.bottom, back.bottom) };
    let plain = [BG, c.active, c.edge];
    for a in end - 1..back_end {
        for b in mid - half..mid + half {
            assert!(plain.contains(&at(a, b)), "{title:?} {edge:?} at {dpi}: ink past the front plate at {a},{b}");
        }
    }
    let ink = (end - half..end - 1).flat_map(|a| (mid - half..mid + half).map(move |b| (a, b)));
    assert!(
        !reaches_end || ink.filter(|&(a, b)| bright(at(a, b))).count() > 0,
        "{title:?} {edge:?} at {dpi}: no title ink near the end"
    );
}
