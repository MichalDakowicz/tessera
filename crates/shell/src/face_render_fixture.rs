//! Offscreen bar fixture for the button look tests: one app's windows in a test `STATE`, the
//! bar painted into a 32-bit DIB at 125 %. Set `TESSERA_FACE_BMP` to a folder to also save
//! each bar as a BMP.

use super::*;
use tessera_core::{ButtonStyle, Theme, ThemeMode};

/// The dark bar colour.
pub(super) const BG: u32 = 0x1C1C1C;

pub(super) const PLAIN: pointer::Pointer = pointer::Pointer { hover: None, pressed: None };

/// A bar installed in this thread's `STATE`. Dropping it destroys the icons it extracted and
/// frees the fonts and bar DIBs made for it.
#[must_use]
pub(super) struct Bar;

impl Drop for Bar {
    fn drop(&mut self) {
        let icons: Vec<HICON> = STATE.with(|s| {
            let mut s = s.borrow_mut();
            let mut v: Vec<HICON> = s.wins.drain(..).map(|w| w.icon).collect();
            v.extend(s.pins.drain(..).map(|p| p.icon));
            v
        });
        // Scaled copies are keyed by icon handle: drop them before the handles can be reused.
        logo::clear_cache();
        // SAFETY: every icon came from `explorer_icon` and is owned here only; the fonts and
        // DIBs were made on this thread by `install` and `render`, and no paint is running.
        unsafe {
            for icon in icons.into_iter().filter(|i| !i.is_invalid()) {
                let _ = DestroyIcon(icon);
            }
            dpi::free_fonts();
        }
        surface::release(surface::Slot::Bar);
    }
}

/// One app: `n` windows of the same exe, the first focused when `active`, on a dark bar.
pub(super) fn install(style: ButtonStyle, edge: Edge, n: usize, active: bool, pointer: pointer::Pointer) -> Bar {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let mut cfg = Config { theme: Theme { mode: ThemeMode::Dark, ..Theme::default() }, ..Default::default() };
        cfg.taskbar.button_style = style;
        cfg.taskbar.position = edge;
        cfg.taskbar.show_start = false;
        cfg.taskbar.show_clock = false;
        cfg.taskbar.sync_windows_pins = false;
        s.cfg = cfg;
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
                title_px: 0,
            })
            .collect();
        s.active = if active { s.wins[0].hwnd } else { HWND::default() };
        s.pointer = pointer;
    });
    let bar = Bar;
    configure(|_| {});
    bar
}

/// Change the config of the installed bar, then rebuild its palette, fonts and title widths.
/// The pill accent is the default Windows blue as `resolve_palette` reads it from
/// `AccentPalette`: Light 2 on a dark bar, Dark 1 on a light one.
pub(super) fn configure(f: impl FnOnce(&mut Config)) {
    configure_at(120, f);
}

/// `configure` at `dpi`.
pub(super) fn configure_at(dpi: u32, f: impl FnOnce(&mut Config)) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        f(&mut s.cfg);
        s.pal = tessera_core::palette(&s.cfg.theme, true, None);
        s.pal.accent_pill = if tessera_core::bar_is_dark(&s.pal) { 0x4CC2FF } else { 0x0067C0 };
    });
    // SAFETY: test thread with no paint running; the old fonts are freed after the swap.
    unsafe { dpi::set(dpi) };
}

/// File Explorer's own icon; owned by the caller, destroyed by `Bar`.
pub(super) fn explorer_icon() -> HICON {
    let mut large = HICON::default();
    // SAFETY: The path is a NUL-terminated literal and `large` a live local for one icon.
    unsafe { ExtractIconExW(w!(r"C:\Windows\explorer.exe"), 0, Some(&mut large), None, 1) };
    large
}

/// The bar client at the installed DPI: `len` px along the bar.
pub(super) fn client_len(edge: Edge, len: i32) -> RECT {
    let t = thickness(24, STATE.with(|s| s.borrow().dpi));
    let (right, bottom) = if is_horizontal(edge) { (len, t) } else { (t, len) };
    RECT { right, bottom, ..Default::default() }
}

pub(super) fn client(edge: Edge) -> RECT {
    client_len(edge, 160)
}

/// A painted bar: the first pin or window button and the pixels as 0xAARRGGBB.
pub(super) struct Shot {
    pub b: RECT,
    w: i32,
    px: Vec<u32>,
}

impl Shot {
    pub fn rgb(&self, x: i32, y: i32) -> u32 {
        self.argb(x, y) & 0xFF_FFFF
    }

    pub fn argb(&self, x: i32, y: i32) -> u32 {
        self.px[(y * self.w + x) as usize]
    }
}

/// Paint the bar into a top-down 32-bit DIB, the way the window gets it.
pub(super) fn shoot(c: RECT, name: &str) -> Shot {
    let b =
        with_bar_layout(c, |_, l| l.buttons.iter().find(|b| matches!(b.kind, Kind::Win(_) | Kind::Pin(_))).unwrap().r);
    let n = (c.right * c.bottom) as usize;
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: c.right,
            biHeight: -c.bottom,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: The test owns the DC and DIB, deselects the DIB before deleting it, and reads its
    // `n` pixels only after `GdiFlush`. GDI+ is started and left running for other tests.
    let px = unsafe {
        logo::startup();
        let mut bits: *mut c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, dib.into());
        paint_frame(dc, c);
        let _ = GdiFlush();
        let px = std::slice::from_raw_parts(bits as *const u32, n).to_vec();
        SelectObject(dc, old);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(dc);
        px
    };
    if let Some(dir) = std::env::var_os("TESSERA_FACE_BMP") {
        save_bmp(&std::path::Path::new(&dir).join(format!("{name}.bmp")), c.right, c.bottom, &px);
    }
    Shot { b, w: c.right, px }
}

/// `shoot` on the default bar, as the button rect and an 0xRRGGBB reader.
pub(super) fn render(edge: Edge, name: &str) -> (RECT, impl Fn(i32, i32) -> u32) {
    let shot = shoot(client(edge), name);
    (shot.b, move |x, y| shot.rgb(x, y))
}

/// Save opaque: the alpha path's premultiplied pixels show as they look over black.
fn save_bmp(path: &std::path::Path, w: i32, h: i32, px: &[u32]) {
    let size = 54 + px.len() * 4;
    let mut b = Vec::with_capacity(size);
    b.extend_from_slice(b"BM");
    for v in [size as u32, 0, 54, 40, w as u32, (-h) as u32] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(&[1, 0, 32, 0]);
    b.extend_from_slice(&[0; 24]);
    px.iter().for_each(|p| b.extend_from_slice(&(p | 0xFF00_0000).to_le_bytes()));
    std::fs::write(path, b).unwrap();
}
