//! The Windows logo, rendered from the vector file Windows itself ships:
//! `SystemApps\MicrosoftWindows.Client.Core_*\Icons\WindowsLogo.svg`.
//!
//! The SVG is a single path with a linear gradient. It is parsed once at start
//! up, rasterised through GDI+ into a premultiplied 32-bit DIB at the size it
//! will be drawn, and GDI+ is shut down again. After that drawing is one
//! `AlphaBlend`.

use std::ffi::c_void;

use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::*;

/// GDI+ PixelFormat32bppPARGB.
const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;

const SVG_PATH: &str = r"C:\Windows\SystemApps\MicrosoftWindows.Client.Core_cw5n1h2txyewy\Icons\WindowsLogo.svg";

/// Same content as the system file, used only if that file is missing.
const FALLBACK_SVG: &str = r##"<svg viewBox="0 0 12 12"><path d="M5.5 11.5H0.5C0.223858 11.5 8.05325e-09 11.2761 0 11V6H5.5V11.5ZM11.5 11C11.5 11.2761 11.2761 11.5 11 11.5H6V6H11.5V11ZM5.5 5.5H0V0.5C0 0.223858 0.223858 8.05318e-09 0.5 0H5.5V5.5ZM11 0C11.2761 0 11.5 0.223858 11.5 0.5V5.5H6V0H11Z"/><linearGradient x1="1.74259" y1="3.09048e-07" x2="9.23502" y2="11.5"><stop stop-color="#4DD2FF"/><stop offset="0.75" stop-color="#0078D4"/></linearGradient></svg>"##;

pub struct Logo {
    pub bmp: HBITMAP,
    pub px: i32,
}

enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Cubic([f32; 6]),
    Close,
}

/// Value of `name="..."` inside `s`.
fn attr<'a>(s: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let start = s.find(&key)? + key.len();
    let end = s[start..].find('"')? + start;
    Some(&s[start..end])
}

fn num(s: &str) -> Option<f32> {
    s.trim().parse().ok()
}

fn numbers(d: &str) -> Vec<f32> {
    let b = d.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'-' || c == b'+' || c == b'.' || c.is_ascii_digit() {
            let s = i;
            i += 1;
            while i < b.len() {
                let c = b[i];
                let exp_sign = (c == b'-' || c == b'+') && matches!(b[i - 1], b'e' | b'E');
                if c.is_ascii_digit() || c == b'.' || c == b'e' || c == b'E' || exp_sign {
                    i += 1;
                } else {
                    break;
                }
            }
            if let Some(v) = d[s..i].parse::<f32>().ok() {
                out.push(v);
            }
        } else {
            i += 1;
        }
    }
    out
}

/// Parses the absolute commands M L H V C Z, which is all the logo uses.
fn parse_path(d: &str) -> Vec<Seg> {
    let mut segs = vec![];
    let (mut cx, mut cy) = (0.0f32, 0.0f32);
    let mut start = 0;
    let mut cmds: Vec<(char, usize)> = d.char_indices().filter(|(_, c)| c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E')).map(|(i, c)| (c, i)).collect();
    cmds.push(('\0', d.len()));
    for w in cmds.windows(2) {
        let (cmd, at) = w[0];
        let args = numbers(&d[at + 1..w[1].1]);
        let _ = start;
        match cmd {
            'M' if args.len() >= 2 => {
                (cx, cy) = (args[0], args[1]);
                start = segs.len();
                segs.push(Seg::Move(cx, cy));
            }
            'L' if args.len() >= 2 => {
                (cx, cy) = (args[0], args[1]);
                segs.push(Seg::Line(cx, cy));
            }
            'H' if !args.is_empty() => {
                cx = args[0];
                segs.push(Seg::Line(cx, cy));
            }
            'V' if !args.is_empty() => {
                cy = args[0];
                segs.push(Seg::Line(cx, cy));
            }
            'C' if args.len() >= 6 => {
                segs.push(Seg::Cubic([args[0], args[1], args[2], args[3], args[4], args[5]]));
                (cx, cy) = (args[4], args[5]);
            }
            'Z' => segs.push(Seg::Close),
            _ => {}
        }
    }
    segs
}

fn hex_argb(s: &str) -> u32 {
    0xFF00_0000 | u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0xFFFFFF)
}

/// Rasterise the system logo at `px` by `px`. `None` if GDI+ is unavailable.
pub unsafe fn render(px: i32) -> Option<Logo> {
    let svg = std::fs::read_to_string(SVG_PATH).unwrap_or_else(|_| FALLBACK_SVG.to_string());
    let d = attr(&svg[svg.find("<path")?..], "d")?;
    let segs = parse_path(d);
    let view = attr(&svg, "viewBox").map(numbers).filter(|v| v.len() == 4).map(|v| v[2]).unwrap_or(12.0);

    let grad = &svg[svg.find("<linearGradient")?..];
    let (x1, y1) = (num(attr(grad, "x1")?)?, num(attr(grad, "y1")?)?);
    let (x2, y2) = (num(attr(grad, "x2")?)?, num(attr(grad, "y2")?)?);
    let mut colors = vec![];
    let mut pos = vec![];
    for stop in grad.split("<stop ").skip(1) {
        let tag = &stop[..stop.find('>')?];
        pos.push(attr(tag, "offset").and_then(num).unwrap_or(0.0));
        colors.push(hex_argb(attr(tag, "stop-color")?));
    }
    if colors.len() < 2 {
        return None;
    }
    if *pos.last()? < 1.0 {
        pos.push(1.0);
        colors.push(*colors.last()?);
    }

    // Premultiplied top-down DIB that GDI+ draws straight into.
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: px,
            biHeight: -px,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let bmp = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;

    let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    let mut token = 0usize;
    if GdiplusStartup(&mut token, &input, std::ptr::null_mut()) != Status(0) {
        let _ = DeleteObject(bmp.into());
        return None;
    }
    let mut bitmap: *mut GpBitmap = std::ptr::null_mut();
    let mut g: *mut GpGraphics = std::ptr::null_mut();
    let mut path: *mut GpPath = std::ptr::null_mut();
    let mut brush: *mut GpLineGradient = std::ptr::null_mut();
    let mut ok = GdipCreateBitmapFromScan0(px, px, px * 4, PIXEL_FORMAT_32BPP_PARGB, Some(bits as *const u8), &mut bitmap) == Status(0)
        && GdipGetImageGraphicsContext(bitmap as *mut GpImage, &mut g) == Status(0)
        && GdipCreatePath(FillModeWinding, &mut path) == Status(0);
    if ok {
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        let s = px as f32 / view;
        GdipScaleWorldTransform(g, s, s, MatrixOrderPrepend);
        let (mut cx, mut cy) = (0.0f32, 0.0f32);
        for seg in &segs {
            match *seg {
                Seg::Move(x, y) => {
                    GdipStartPathFigure(path);
                    (cx, cy) = (x, y);
                }
                Seg::Line(x, y) => {
                    GdipAddPathLine(path, cx, cy, x, y);
                    (cx, cy) = (x, y);
                }
                Seg::Cubic(c) => {
                    GdipAddPathBezier(path, cx, cy, c[0], c[1], c[2], c[3], c[4], c[5]);
                    (cx, cy) = (c[4], c[5]);
                }
                Seg::Close => {
                    GdipClosePathFigure(path);
                }
            }
        }
        let (p1, p2) = (PointF { X: x1, Y: y1 }, PointF { X: x2, Y: y2 });
        ok = GdipCreateLineBrush(&p1, &p2, colors[0], *colors.last().unwrap(), WrapModeTile, &mut brush) == Status(0)
            && GdipSetLinePresetBlend(brush, colors.as_ptr(), pos.as_ptr(), colors.len() as i32) == Status(0)
            && GdipFillPath(g, brush as *mut GpBrush, path) == Status(0);
    }
    if !brush.is_null() {
        GdipDeleteBrush(brush as *mut GpBrush);
    }
    if !path.is_null() {
        GdipDeletePath(path);
    }
    if !g.is_null() {
        GdipDeleteGraphics(g);
    }
    if !bitmap.is_null() {
        GdipDisposeImage(bitmap as *mut GpImage);
    }
    GdiplusShutdown(token);
    if ok {
        Some(Logo { bmp, px })
    } else {
        let _ = DeleteObject(bmp.into());
        None
    }
}

/// Draw the logo with its top-left corner at `x`, `y`.
pub unsafe fn draw(hdc: HDC, logo: &Logo, x: i32, y: i32) {
    let src = CreateCompatibleDC(Some(hdc));
    let old = SelectObject(src, logo.bmp.into());
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    let _ = AlphaBlend(hdc, x, y, logo.px, logo.px, src, 0, 0, logo.px, logo.px, blend);
    SelectObject(src, old);
    let _ = DeleteDC(src);
}
