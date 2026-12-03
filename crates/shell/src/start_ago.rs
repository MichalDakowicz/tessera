//! When a recent file was last opened, as the Recommended list's secondary line: "Just now",
//! "5m ago", "2h ago", "Yesterday", the weekday within the week, then the short date. Weekday
//! and date come from the user's locale. Days are local days under the time zone's rules at
//! each time, so a file from before a daylight saving change lands on its own day. Made once
//! per file on the Start scan thread.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::{GetDateFormatEx, DATE_SHORTDATE, ENUM_DATE_FORMATS_FLAGS};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
use windows::Win32::System::Time::{SystemTimeToTzSpecificLocalTime, TIME_ZONE_INFORMATION};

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

/// Classify a time `elapsed` seconds ago, local `then`, against local `now` (local seconds since
/// 1970). Under an hour counts in minutes whatever the day; the rest of today in hours; then
/// calendar days. A time in the future (a clock change) is "now".
pub(super) fn ago(elapsed: i64, now: i64, then: i64) -> Ago {
    let days = now.div_euclid(DAY) - then.div_euclid(DAY);
    match elapsed {
        ..60 => Ago::Now,
        60..3600 => Ago::Minutes(elapsed / 60),
        _ if days <= 0 => Ago::Hours(elapsed / 3600),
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

/// UTC seconds since 1970 in local seconds, under zone `tz` (the current one when `None`) with
/// its daylight saving rules at that time; `None` outside the years Windows can convert.
fn local(utc: i64, tz: Option<&TIME_ZONE_INFORMATION>) -> Option<i64> {
    let (y, m, d) = civil(utc.div_euclid(DAY));
    let s = utc.rem_euclid(DAY);
    let year = u16::try_from(y).ok().filter(|y| (1601..=30827).contains(y))?;
    let t = SYSTEMTIME {
        wYear: year,
        wMonth: m,
        wDay: d,
        wHour: (s / 3600) as u16,
        wMinute: (s % 3600 / 60) as u16,
        wSecond: (s % 60) as u16,
        ..Default::default()
    };
    let mut out = SYSTEMTIME::default();
    // SAFETY: `tz` is null or a live struct, and `t` and `out` are live locals for the call.
    unsafe { SystemTimeToTzSpecificLocalTime(tz.map(std::ptr::from_ref), &t, &mut out) }.ok()?;
    Some(secs(&out))
}

/// The text for files opened at UTC seconds since 1970, against one clock reading.
pub(super) struct Clock {
    /// Now in UTC and in local seconds.
    utc: i64,
    now: i64,
}

impl Clock {
    pub(super) fn now() -> Clock {
        // SAFETY: both calls only fill a returned struct.
        let (local_now, utc) = unsafe { (GetLocalTime(), GetSystemTime()) };
        Clock { utc: secs(&utc), now: secs(&local_now) }
    }

    /// The secondary line for a file opened at `utc` seconds since 1970.
    pub(super) fn text(&self, utc: i64) -> String {
        // Today's offset only when Windows cannot convert the time.
        let then = local(utc, None).unwrap_or(utc + self.now - self.utc);
        self.text_at(utc, then)
    }

    /// The secondary line for a file opened at `utc`, which is `then` local time.
    fn text_at(&self, utc: i64, then: i64) -> String {
        match ago(self.utc - utc, self.now, then) {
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

    /// `ago` for a time `d` seconds before local `now`, with no zone change between.
    fn back(now: i64, d: i64) -> Ago {
        ago(d, now, now - d)
    }

    #[test]
    fn steps_from_minutes_to_dates() {
        // Noon on day 20000.
        let now = 20_000 * DAY + 12 * H;
        assert_eq!(back(now, 0), Ago::Now);
        assert_eq!(back(now, -500), Ago::Now, "a future time is now");
        assert_eq!(back(now, 59), Ago::Now);
        assert_eq!(back(now, 60), Ago::Minutes(1));
        assert_eq!(back(now, 3599), Ago::Minutes(59));
        assert_eq!(back(now, 2 * H), Ago::Hours(2));
        assert_eq!(back(now, 12 * H), Ago::Hours(12));
        assert_eq!(back(now, 12 * H + 1), Ago::Yesterday);
        assert_eq!(back(now, 36 * H), Ago::Yesterday);
        assert_eq!(back(now, 37 * H), Ago::Weekday);
        assert_eq!(back(now, 6 * DAY), Ago::Weekday);
        assert_eq!(back(now, 7 * DAY), Ago::Date);
    }

    #[test]
    fn minutes_win_over_the_day_change() {
        // 00:10, a file from 23:50 the day before.
        let now = 20_000 * DAY + 600;
        assert_eq!(back(now, 1200), Ago::Minutes(20));
        assert_eq!(back(now, 2 * H), Ago::Yesterday);
    }

    /// Central European time: UTC+1, UTC+2 from the last Sunday of March 02:00 to the last
    /// Sunday of October 03:00.
    fn cet() -> TIME_ZONE_INFORMATION {
        let at = |month, hour| SYSTEMTIME { wMonth: month, wDayOfWeek: 0, wDay: 5, wHour: hour, ..Default::default() };
        TIME_ZONE_INFORMATION {
            Bias: -60,
            StandardDate: at(10, 3),
            DaylightDate: at(3, 2),
            DaylightBias: -60,
            ..Default::default()
        }
    }

    #[test]
    fn days_follow_the_zone_rules_at_the_time() {
        let tz = cet();
        let utc = |d: u16, h: i64, m: i64| days(2026, 10, d) * DAY + h * H + m * 60;
        // Monday 26 October 00:30 CET, after the change on Sunday 25 October.
        let now_utc = utc(25, 23, 30);
        let now = local(now_utc, Some(&tz)).unwrap();
        assert_eq!(now, days(2026, 10, 26) * DAY + 30 * 60);
        // Sunday 00:30 CEST, still summer time: 22:30 UTC on Saturday.
        let then_utc = utc(24, 22, 30);
        let then = local(then_utc, Some(&tz)).unwrap();
        assert_eq!(then, days(2026, 10, 25) * DAY + 30 * 60);
        assert_eq!(ago(now_utc - then_utc, now, then), Ago::Yesterday);
        // Today's offset (+1) would have put it on Saturday.
        assert_eq!(ago(now_utc - then_utc, now, then_utc + H), Ago::Weekday);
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
        let now = 20_000 * DAY + 12 * H;
        let c = Clock { utc: now, now };
        assert_eq!(c.text_at(now - 30, now - 30), "Just now");
        assert_eq!(c.text_at(now - 5 * 60, now - 5 * 60), "5m ago");
        assert_eq!(c.text_at(now - 2 * H, now - 2 * H), "2h ago");
        assert_eq!(c.text_at(now - 20 * H, now - 20 * H), "Yesterday");
        assert!(!c.text_at(now - 3 * DAY, now - 3 * DAY).is_empty());
        assert!(!c.text_at(now - 30 * DAY, now - 30 * DAY).is_empty());
        // Elapsed time comes from UTC: two hours ago is "2h ago" two hours east too.
        let east = Clock { utc: now, now: now + 2 * H };
        assert_eq!(east.text_at(now - 2 * H, now), "2h ago");
    }
}
