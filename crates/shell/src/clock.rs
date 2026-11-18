//! Clock text: formatting and the lines that fit a given width.

use super::*;

/// "HH:MM", or "h:MM AM/PM" with no leading zero on the hour.
pub(crate) fn time_str(hour: u16, min: u16, hour24: bool, ampm: bool) -> String {
    if hour24 {
        return format!("{hour:02}:{min:02}");
    }
    let h = if hour.is_multiple_of(12) { 12 } else { hour % 12 };
    let tail = match (ampm, hour >= 12) {
        (false, _) => "",
        (true, false) => " AM",
        (true, true) => " PM",
    };
    format!("{h}:{min:02}{tail}")
}

pub(crate) fn date_str(day: u16, month: u16, year: u16) -> String {
    format!("{day:02}.{month:02}.{year}")
}

/// Lines to draw for the clock in `avail` px. `measure` returns a text width.
/// The date line is added only if wanted and it fits; the time drops AM/PM
/// when it does not fit (nothing is ever shrunk).
pub(crate) fn lines(
    t: &SYSTEMTIME,
    hour24: bool,
    show_date: bool,
    avail: i32,
    measure: impl Fn(&str) -> i32,
) -> Vec<String> {
    let mut time = time_str(t.wHour, t.wMinute, hour24, true);
    if !hour24 && measure(&time) > avail {
        time = time_str(t.wHour, t.wMinute, false, false);
    }
    let mut out = vec![time];
    if show_date {
        let d = date_str(t.wDay, t.wMonth, t.wYear);
        if measure(&d) <= avail {
            out.push(d);
        }
    }
    out
}

/// Width of `s` in the font selected into `hdc`.
pub(crate) unsafe fn text_width(hdc: HDC, s: &str) -> i32 {
    let mut r = RECT::default();
    let mut t: Vec<u16> = s.encode_utf16().collect();
    DrawTextW(hdc, &mut t, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
    r.right - r.left
}

/// Draw the clock in `r`, lines stacked and centred vertically, aligned right
/// on horizontal bars and centred on vertical ones.
pub(crate) unsafe fn draw(hdc: HDC, r: &RECT, t: &SYSTEMTIME, cfg: &Config, horiz: bool, pad: i32) {
    let inner = RECT { left: r.left + pad, right: r.right - pad, ..*r };
    let avail = inner.right - inner.left;
    let ls = lines(t, cfg.taskbar.clock.hour24, cfg.taskbar.clock.show_date, avail, |s| text_width(hdc, s));
    let lh = line_height(hdc);
    let top = r.top + (r.bottom - r.top - lh * ls.len() as i32) / 2;
    let align = if horiz { DT_RIGHT } else { DT_CENTER };
    for (i, l) in ls.iter().enumerate() {
        let mut lr = RECT { top: top + lh * i as i32, bottom: top + lh * (i as i32 + 1), ..inner };
        text(hdc, l, &mut lr, align | DT_VCENTER | DT_SINGLELINE);
    }
}

unsafe fn line_height(hdc: HDC) -> i32 {
    let mut r = RECT::default();
    let mut t: Vec<u16> = "Ag".encode_utf16().collect();
    DrawTextW(hdc, &mut t, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
    r.bottom - r.top
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(h: u16, m: u16) -> SYSTEMTIME {
        SYSTEMTIME { wYear: 2026, wMonth: 3, wDay: 7, wHour: h, wMinute: m, ..Default::default() }
    }
    // 7 px per character.
    fn w(s: &str) -> i32 {
        s.chars().count() as i32 * 7
    }

    #[test]
    fn time_formats() {
        assert_eq!(time_str(9, 5, true, true), "09:05");
        assert_eq!(time_str(0, 5, false, true), "12:05 AM");
        assert_eq!(time_str(12, 0, false, true), "12:00 PM");
        assert_eq!(time_str(15, 7, false, true), "3:07 PM");
        assert_eq!(time_str(15, 7, false, false), "3:07");
        assert_eq!(date_str(7, 3, 2026), "07.03.2026");
    }

    #[test]
    fn lines_by_width() {
        let l = lines(&st(15, 7), true, true, 100, w);
        assert_eq!(l, ["15:07", "07.03.2026"]);
        let l = lines(&st(15, 7), true, false, 100, w);
        assert_eq!(l, ["15:07"]);
        // 12 h fits with AM/PM and date at 100 px.
        assert_eq!(lines(&st(15, 7), false, true, 100, w), ["3:07 PM", "07.03.2026"]);
        // 40 px: AM/PM dropped, date dropped.
        assert_eq!(lines(&st(15, 7), false, true, 40, w), ["3:07"]);
        // 24 h at 40 px: time only.
        assert_eq!(lines(&st(15, 7), true, true, 40, w), ["15:07"]);
    }
}
