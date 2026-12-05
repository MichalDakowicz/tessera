//! Offscreen paint of bar buttons at 125 %, checked against pixels measured on a Windows 11
//! dark taskbar. Set `TESSERA_FACE_BMP` to a folder to also save each bar as a BMP.

use super::*;
use tessera_core::{ButtonStyle, Theme, ThemeMode};

const BG: u32 = 0x1C1C1C;

/// One app: `n` windows of the same exe, the first focused when `active`.
fn install(style: ButtonStyle, edge: Edge, n: usize, active: bool, pointer: pointer::Pointer) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let mut cfg = Config { theme: Theme { mode: ThemeMode::Dark, ..Theme::default() }, ..Default::default() };
        cfg.taskbar.button_style = style;
        cfg.taskbar.position = edge;
        cfg.taskbar.show_start = false;
        cfg.taskbar.show_clock = false;
        cfg.taskbar.sync_windows_pins = false;
        s.cfg = cfg;
        s.dpi = 120;
        s.pal = tessera_core::palette(&s.cfg.theme, true, None);
        // The default Windows blue, as `resolve_palette` reads it from `AccentPalette`.
        s.pal.accent_pill = 0x4CC2FF;
        s.pins.clear();
        s.wins = (0..n)
            .map(|i| Win {
                hwnd: HWND((i + 1) as *mut c_void),
                title: format!("Window {i}"),
                exe: "explorer.exe".into(),
                icon: explorer_icon(),
                img: None,
                aumid: None,
                path: String::new(),
                title_px: 80,
            })
            .collect();
        s.active = if active { s.wins[0].hwnd } else { HWND::default() };
        s.pointer = pointer;
        s.invalidate_layout();
    });
}

/// File Explorer's own icon for the saved pictures; nothing is checked under it.
fn explorer_icon() -> HICON {
    let mut large = HICON::default();
    // SAFETY: The path is a NUL-terminated literal and `large` a live local for one icon.
    unsafe { ExtractIconExW(w!(r"C:\Windows\explorer.exe"), 0, Some(&mut large), None, 1) };
    large
}

fn client(edge: Edge) -> RECT {
    let t = thickness(24, 120);
    let (right, bottom) = if is_horizontal(edge) { (160, t) } else { (t, 160) };
    RECT { right, bottom, ..Default::default() }
}

/// Paint offscreen and return the button rect and a pixel reader (0xRRGGBB).
fn render(edge: Edge, name: &str) -> (RECT, impl Fn(i32, i32) -> u32) {
    let c = client(edge);
    let button =
        with_bar_layout(c, |_, l| l.buttons.iter().find(|b| matches!(b.kind, Kind::Win(_) | Kind::Pin(_))).unwrap().r);
    let mut px = vec![0u32; (c.right * c.bottom) as usize];
    // SAFETY: The test owns the DCs and bitmap, deselects the bitmap before deleting it, and
    // starts GDI+ (left running for other tests).
    unsafe {
        logo::startup();
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, c.right, c.bottom);
        ReleaseDC(None, screen);
        let old = SelectObject(dc, bitmap.into());
        paint_frame(dc, c);
        for y in 0..c.bottom {
            for x in 0..c.right {
                let v = GetPixel(dc, x, y).0;
                px[(y * c.right + x) as usize] = ((v & 0xFF) << 16) | (v & 0xFF00) | ((v >> 16) & 0xFF);
            }
        }
        SelectObject(dc, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
    }
    if let Some(dir) = std::env::var_os("TESSERA_FACE_BMP") {
        save_bmp(&std::path::Path::new(&dir).join(format!("{name}.bmp")), c.right, c.bottom, &px);
    }
    let w = c.right;
    (button, move |x, y| px[(y * w + x) as usize])
}

fn save_bmp(path: &std::path::Path, w: i32, h: i32, px: &[u32]) {
    let size = 54 + px.len() * 4;
    let mut b = Vec::with_capacity(size);
    b.extend_from_slice(b"BM");
    for v in [size as u32, 0, 54, 40, w as u32, (-h) as u32] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(&[1, 0, 32, 0]);
    b.extend_from_slice(&[0; 24]);
    px.iter().for_each(|p| b.extend_from_slice(&p.to_le_bytes()));
    std::fs::write(path, b).unwrap();
}

const PLAIN: pointer::Pointer = pointer::Pointer { hover: None, pressed: None };

#[test]
fn focused_group_matches_the_windows_11_capture() {
    install(ButtonStyle::Windows, Edge::Bottom, 2, true, PLAIN);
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
    install(ButtonStyle::Windows, Edge::Bottom, 1, false, PLAIN);
    let (b, at) = render(Edge::Bottom, "running");
    let cx = (b.left + b.right) / 2;
    assert_eq!((at(b.left + 8, 30), at(cx, 5)), (BG, BG));
    assert_eq!((at(cx - 3, 51), at(cx + 2, 52)), (0x8E8E8E, 0x8E8E8E));
    assert_eq!((at(cx - 7, 51), at(cx + 7, 51), at(cx, 49)), (BG, BG, BG));
}

#[test]
fn pinned_app_with_no_windows_has_no_plate_or_pill() {
    install(ButtonStyle::Windows, Edge::Bottom, 0, false, PLAIN);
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
        install(ButtonStyle::Windows, Edge::Bottom, 1, true, PLAIN);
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
        install(ButtonStyle::Windows, edge, 1, true, PLAIN);
        let (b, at) = render(edge, if outer { "left" } else { "right" });
        let cy = (b.top + b.bottom) / 2;
        // The middle column of the 4 px pill, 1 px off the 50 px plate.
        let x = if outer { b.left + 7 } else { b.right - 8 };
        assert_eq!((at(x, cy), at(x, cy - 9), at(x, cy + 8)), (0x4CC2FF, 0x4CC2FF, 0x4CC2FF), "{edge:?}");
    }
}

#[test]
fn classic_keeps_its_face_and_long_bar() {
    install(ButtonStyle::Classic, Edge::Bottom, 1, true, PLAIN);
    let (b, at) = render(Edge::Bottom, "classic");
    // Classic faces span the button width, inset 5 px across the bar only.
    assert_eq!(at(b.left + 2, 30), 0x282828);
    let p = STATE.with(|s| s.borrow().pal);
    let cx = (b.left + b.right) / 2;
    assert!((40..56).any(|y| at(cx, y) == p.indicator_active));
}
