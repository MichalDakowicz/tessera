//! The clock: its minute timer, formatting by the Windows locale and the lines that fit a
//! given width.

use super::*;
use windows::Win32::Globalization::{GetDateFormatEx, GetTimeFormatEx, DATE_SHORTDATE, TIME_FORMAT_FLAGS};

pub(crate) unsafe fn arm_clock(hwnd: HWND) {
    let t = GetLocalTime();
    let ms = 60_000 - (t.wSecond as u32 * 1000 + t.wMilliseconds as u32) + 50;
    SetTimer(Some(hwnd), CLOCK_TIMER, ms, None);
}

/// Run the minute timer only while the clock is shown, so a hidden clock never wakes the shell.
pub(crate) unsafe fn sync_clock(hwnd: HWND) {
    if STATE.with(|s| s.borrow().cfg.taskbar.show_clock) {
        arm_clock(hwnd);
    } else {
        let _ = KillTimer(Some(hwnd), CLOCK_TIMER);
    }
}

/// Time format picture: 24 h is zero padded, 12 h uses the locale's AM/PM designators.
pub(crate) fn time_pattern(hour24: bool, ampm: bool) -> PCWSTR {
    match (hour24, ampm) {
        (true, _) => w!("HH:mm"),
        (false, true) => w!("h:mm tt"),
        (false, false) => w!("h:mm"),
    }
}

/// Run a `Get*FormatEx` style call into a stack buffer and return the text.
/// `call` gets the buffer and returns the length written including the NUL (0 on failure).
fn format_with(call: impl FnOnce(&mut [u16]) -> i32) -> String {
    let mut buf = [0u16; 64];
    let n = call(&mut buf);
    let n = (n.max(1) as usize - 1).min(buf.len());
    String::from_utf16_lossy(&buf[..n]).trim().to_string()
}

/// The time in the user's locale. `pattern` must be NUL terminated (see `time_pattern`);
/// `t` is a live SYSTEMTIME.
///
/// # Safety
///
/// `t` must be a valid `SYSTEMTIME`; `time_pattern` yields a static NUL-terminated wide string and
/// `GetTimeFormatEx` writes into the 64-`u16` stack buffer.
pub(crate) unsafe fn time_str(t: &SYSTEMTIME, hour24: bool, ampm: bool) -> String {
    format_with(|b| GetTimeFormatEx(PCWSTR::null(), TIME_FORMAT_FLAGS(0), Some(t), time_pattern(hour24, ampm), Some(b)))
}

/// The short date in the user's locale (order, separators and calendar).
///
/// # Safety
///
/// `t` must be a valid `SYSTEMTIME`; `GetDateFormatEx` writes into the 64-`u16` stack buffer.
pub(crate) unsafe fn date_str(t: &SYSTEMTIME) -> String {
    format_with(|b| GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, Some(t), PCWSTR::null(), Some(b), PCWSTR::null()))
}

/// Pick the clock lines for `avail` px from ready-made text. The date line is added only if
/// wanted and it fits; the time drops AM/PM when it does not fit (nothing is ever shrunk).
pub(crate) fn fit(
    time: String,
    time_short: String,
    date: Option<String>,
    avail: i32,
    measure: impl Fn(&str) -> i32,
) -> Vec<String> {
    let time = if measure(&time) > avail && !time_short.is_empty() { time_short } else { time };
    let mut out = vec![time];
    if let Some(d) = date.filter(|d| !d.is_empty() && measure(d) <= avail) {
        out.push(d);
    }
    out
}

/// Lines to draw for the clock in `avail` px. `measure` returns a text width.
///
/// # Safety
///
/// `t` must be a valid `SYSTEMTIME` for `time_str` and `date_str`.
pub(crate) unsafe fn lines(
    t: &SYSTEMTIME,
    hour24: bool,
    show_date: bool,
    avail: i32,
    measure: impl Fn(&str) -> i32,
) -> Vec<String> {
    let short = if hour24 { String::new() } else { time_str(t, false, false) };
    fit(time_str(t, hour24, true), short, show_date.then(|| date_str(t)), avail, measure)
}

/// Width of `s` in the font selected into `hdc`.
///
/// # Safety
///
/// `hdc` must be a live GDI device context with the clock font selected.
pub(crate) unsafe fn text_width(hdc: HDC, s: &str) -> i32 {
    let mut r = RECT::default();
    let mut t: Vec<u16> = s.encode_utf16().collect();
    DrawTextW(hdc, &mut t, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
    r.right - r.left
}

/// Draw the clock in `r`, lines stacked and centred vertically, aligned right
/// on horizontal bars and centred on vertical ones. `cache` keeps the formatted lines, so a
/// second pass of the same frame reuses them instead of formatting again.
///
/// # Safety
///
/// `hdc` must be a live GDI device context with the clock font selected, and `t` must be a valid
/// `SYSTEMTIME`.
pub(crate) unsafe fn draw(
    hdc: HDC,
    r: &RECT,
    t: &SYSTEMTIME,
    cfg: &Config,
    horiz: bool,
    pad: i32,
    cache: &mut Option<Vec<String>>,
) {
    let inner = RECT { left: r.left + pad, right: r.right - pad, ..*r };
    let avail = inner.right - inner.left;
    let ls = cache.get_or_insert_with(|| {
        lines(t, cfg.taskbar.clock.hour24, cfg.taskbar.clock.show_date, avail, |s| text_width(hdc, s))
    });
    let lh = line_height(hdc);
    let top = r.top + (r.bottom - r.top - lh * ls.len() as i32) / 2;
    let align = if horiz { DT_RIGHT } else { DT_CENTER };
    for (i, l) in ls.iter().enumerate() {
        let mut lr = RECT { top: top + lh * i as i32, bottom: top + lh * (i as i32 + 1), ..inner };
        text(hdc, l, &mut lr, align | DT_VCENTER | DT_SINGLELINE);
    }
}

/// # Safety
///
/// `hdc` must be a live GDI device context with the clock font selected.
unsafe fn line_height(hdc: HDC) -> i32 {
    let mut r = RECT::default();
    let mut t: Vec<u16> = "Ag".encode_utf16().collect();
    DrawTextW(hdc, &mut t, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
    r.bottom - r.top
}

#[cfg(test)]
mod tests {
    use super::*;

    // 7 px per character.
    fn w(s: &str) -> i32 {
        s.chars().count() as i32 * 7
    }
    fn s(x: &str) -> String {
        x.to_string()
    }

    #[test]
    fn fits_wide_bar() {
        assert_eq!(fit(s("3:07 PM"), s("3:07"), Some(s("07.03.2026")), 100, w), ["3:07 PM", "07.03.2026"]);
        assert_eq!(fit(s("23:07"), s(""), None, 100, w), ["23:07"]);
    }

    #[test]
    fn drops_date_then_ampm_on_vertical_bar() {
        // 40 px: "3:07 PM" (49) drops AM/PM, the 10 char date (70) is dropped.
        assert_eq!(fit(s("3:07 PM"), s("3:07"), Some(s("07.03.2026")), 40, w), ["3:07"]);
        // 24 h at 40 px: 23:07 (35) fits, the date does not.
        assert_eq!(fit(s("23:07"), s(""), Some(s("07.03.2026")), 40, w), ["23:07"]);
        // 55 px: AM/PM kept, still no date.
        assert_eq!(fit(s("3:07 PM"), s("3:07"), Some(s("07.03.2026")), 55, w), ["3:07 PM"]);
    }

    #[test]
    fn os_24h_time_is_zero_padded() {
        let t = SYSTEMTIME { wYear: 2026, wMonth: 3, wDay: 7, wHour: 23, wMinute: 5, ..Default::default() };
        // SAFETY: `t` is a valid local SYSTEMTIME.
        let s = unsafe { time_str(&t, true, true) };
        assert!(s.starts_with("23") && s.ends_with("05") && s.chars().count() == 5, "{s}");
        let t = SYSTEMTIME { wHour: 9, ..t };
        // SAFETY: `t` is a valid local SYSTEMTIME.
        assert!(unsafe { time_str(&t, true, true) }.starts_with("09"));
        // SAFETY: `t` is a valid local SYSTEMTIME.
        assert!(!unsafe { date_str(&t) }.is_empty());
    }
}
