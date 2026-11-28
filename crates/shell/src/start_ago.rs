//! When a recent file was last opened, as the Recommended list's secondary line: "Just now",
//! "5m ago", "2h ago", "Yesterday", the weekday within the week, then the short date. Weekday
//! and date come from the user's locale. Made once per file on the Start scan thread.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::{GetDateFormatEx, DATE_SHORTDATE, ENUM_DATE_FORMATS_FLAGS};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};

const DAY: i64 = 86_400;

/// How long ago something happened, in the steps the text uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ago {
    Now,
    Minutes(i64),
    Hours(i64),
    Yesterday,
    /// Earlier this week: the weekday's name.
    Weekday,
    /// A week or more ago: the date.
    Date,
}

/// Classify `then` against `now`, both local seconds since 1970. Under an hour counts in
/// minutes whatever the day; the rest of today in hours; then calendar days. A time in the
/// future (a clock change) is "now".
pub(super) fn ago(now: i64, then: i64) -> Ago {
    let d = now - then;
    let days = now.div_euclid(DAY) - then.div_euclid(DAY);
    match d {
        ..60 => Ago::Now,
        60..3600 => Ago::Minutes(d / 60),
        _ if days == 0 => Ago::Hours(d / 3600),
        _ if days == 1 => Ago::Yesterday,
        _ if days < 7 => Ago::Weekday,
        _ => Ago::Date,
    }
}

/// Year, month and day of day `z` since 1970-01-01 (proleptic Gregorian).
pub(super) fn civil(z: i64) -> (i64, u16, u16) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u16;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u16;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Days since 1970-01-01 of a civil date; the inverse of `civil`.
pub(super) fn days(y: i64, m: u16, d: u16) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = i64::from((m + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn secs(t: &SYSTEMTIME) -> i64 {
    days(i64::from(t.wYear), t.wMonth, t.wDay) * DAY
        + i64::from(t.wHour) * 3600
        + i64::from(t.wMinute) * 60
        + i64::from(t.wSecond)
}

/// The text for files opened at UTC seconds since 1970, against one clock reading.
pub(super) struct Clock {
    /// Local now, and the local offset from UTC, in seconds.
    now: i64,
    offset: i64,
}

impl Clock {
    pub(super) fn now() -> Clock {
        // SAFETY: both calls only fill a returned struct.
        let (local, utc) = unsafe { (GetLocalTime(), GetSystemTime()) };
        let now = secs(&local);
        // Rounded to the quarter hour, which every time zone offset is a multiple of.
        let offset = ((now - secs(&utc)) as f64 / 900.0).round() as i64 * 900;
        Clock { now, offset }
    }

    /// The secondary line for a file opened at `utc` seconds since 1970.
    pub(super) fn text(&self, utc: i64) -> String {
        let then = utc + self.offset;
        match ago(self.now, then) {
            Ago::Now => "Just now".into(),
            Ago::Minutes(n) => format!("{n}m ago"),
            Ago::Hours(n) => format!("{n}h ago"),
            Ago::Yesterday => "Yesterday".into(),
            Ago::Weekday => date(then, w!("dddd")),
            Ago::Date => date(then, PCWSTR::null()),
        }
    }
}

/// Local day `then` (seconds) in the user's locale: `picture`, or the short date when null.
fn date(then: i64, picture: PCWSTR) -> String {
    let z = then.div_euclid(DAY);
    let (y, m, d) = civil(z);
    // 1970-01-01 was a Thursday; Sunday is 0.
    let dow = (z + 4).rem_euclid(7) as u16;
    let t = SYSTEMTIME { wYear: y as u16, wMonth: m, wDayOfWeek: dow, wDay: d, ..Default::default() };
    let flags = if picture.is_null() { DATE_SHORTDATE } else { ENUM_DATE_FORMATS_FLAGS(0) };
    let mut buf = [0u16; 64];
    // SAFETY: `t` is a valid date, `picture` is null or a static terminated string, and the
    // call writes at most `buf.len()` units into the stack buffer.
    let n = unsafe { GetDateFormatEx(PCWSTR::null(), flags, Some(&t), picture, Some(&mut buf), PCWSTR::null()) };
    let n = (n.max(1) as usize - 1).min(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: i64 = 3600;

    #[test]
    fn steps_from_minutes_to_dates() {
        // Noon on day 20000.
        let now = 20_000 * DAY + 12 * H;
        assert_eq!(ago(now, now), Ago::Now);
        assert_eq!(ago(now, now + 500), Ago::Now, "a future time is now");
        assert_eq!(ago(now, now - 59), Ago::Now);
        assert_eq!(ago(now, now - 60), Ago::Minutes(1));
        assert_eq!(ago(now, now - 3599), Ago::Minutes(59));
        assert_eq!(ago(now, now - 2 * H), Ago::Hours(2));
        assert_eq!(ago(now, now - 12 * H), Ago::Hours(12));
        assert_eq!(ago(now, now - 12 * H - 1), Ago::Yesterday);
        assert_eq!(ago(now, now - 36 * H), Ago::Yesterday);
        assert_eq!(ago(now, now - 37 * H), Ago::Weekday);
        assert_eq!(ago(now, now - 6 * DAY), Ago::Weekday);
        assert_eq!(ago(now, now - 7 * DAY), Ago::Date);
    }

    #[test]
    fn minutes_win_over_the_day_change() {
        // 00:10, a file from 23:50 the day before.
        let now = 20_000 * DAY + 600;
        assert_eq!(ago(now, now - 1200), Ago::Minutes(20));
        assert_eq!(ago(now, now - 2 * H), Ago::Yesterday);
    }

    #[test]
    fn civil_dates_round_trip() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(days(1970, 1, 1), 0);
        assert_eq!(civil(days(2026, 11, 28)), (2026, 11, 28));
        assert_eq!(civil(days(2024, 2, 29)), (2024, 2, 29));
        assert_eq!(days(2000, 3, 1) - days(2000, 2, 28), 2);
        assert_eq!(civil(-1), (1969, 12, 31));
        // 2026-11-28 is a Saturday (6).
        assert_eq!((days(2026, 11, 28) + 4).rem_euclid(7), 6);
    }

    #[test]
    fn text_for_recent_steps() {
        let c = Clock { now: 20_000 * DAY + 12 * H, offset: 0 };
        assert_eq!(c.text(c.now - 30), "Just now");
        assert_eq!(c.text(c.now - 5 * 60), "5m ago");
        assert_eq!(c.text(c.now - 2 * H), "2h ago");
        assert_eq!(c.text(c.now - 20 * H), "Yesterday");
        assert!(!c.text(c.now - 3 * DAY).is_empty());
        assert!(!c.text(c.now - 30 * DAY).is_empty());
        // The offset moves a UTC time into the local day.
        let east = Clock { now: c.now, offset: 2 * H };
        assert_eq!(east.text(c.now - 4 * H), "2h ago");
    }
}
