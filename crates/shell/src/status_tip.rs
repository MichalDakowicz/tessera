//! Tooltip text of the status cells, written from the cached snapshots into the tip's reused
//! UTF-16 buffer. Pure; unit tested in `status_tip_tests.rs`.

use std::fmt::{self, Write};

use crate::status_glyph::{Battery, Network, Power, Status, Transport, Volume};
use crate::status_layout::StatusItem;

/// Longest network name put in the single-line tip, in characters; longer names end in "…" so
/// the connectivity after them stays visible.
const NAME_MAX: usize = 40;

/// Appends formatted text to a UTF-16 buffer without an intermediate `String`.
struct Utf16<'a>(&'a mut Vec<u16>);

impl Write for Utf16<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.0.extend(s.encode_utf16());
        Ok(())
    }
}

/// Append the tip text of `item` to `out` (no closing NUL).
pub(crate) fn write(out: &mut Vec<u16>, item: StatusItem, s: &Status) {
    let w = &mut Utf16(out);
    // Writing into a Vec cannot fail.
    let _ = match item {
        StatusItem::Volume => volume(w, s.volume),
        StatusItem::Network => network(w, s.network, &s.net_name),
        StatusItem::Battery => battery(w, &s.battery),
        StatusItem::Notifications => w.write_str("Notification Center"),
    };
}

fn volume(w: &mut Utf16, v: Volume) -> fmt::Result {
    match v {
        Volume::Unavailable => w.write_str("No audio output device is installed"),
        Volume::Live { percent, muted: false } => write!(w, "Volume {percent}%"),
        Volume::Live { percent, muted: true } => write!(w, "Volume muted ({percent}%)"),
    }
}

fn network(w: &mut Utf16, n: Network, name: &str) -> fmt::Result {
    let Network::Connected { transport, internet, .. } = n else {
        return w.write_str(match n {
            Network::Disconnected => "Not connected",
            _ => "Network status unavailable",
        });
    };
    let name = name.trim();
    if name.is_empty() {
        w.write_str(match transport {
            Transport::Wifi => "Wi-Fi",
            Transport::Ethernet => "Ethernet",
            Transport::Other => "Network",
        })?;
    } else {
        bounded(w, name)?;
    }
    w.write_str(if internet { " (Internet access)" } else { " (No Internet)" })
}

/// `name` cut to `NAME_MAX` characters, control characters shown as spaces.
fn bounded(w: &mut Utf16, name: &str) -> fmt::Result {
    let long = name.chars().nth(NAME_MAX).is_some();
    let keep = if long { NAME_MAX - 1 } else { NAME_MAX };
    for c in name.chars().take(keep) {
        w.write_char(if c.is_control() { ' ' } else { c })?;
    }
    if long {
        w.write_char('…')?;
    }
    Ok(())
}

fn battery(w: &mut Utf16, b: &Battery) -> fmt::Result {
    let state = match b.power {
        Power::Charging => Some("charging"),
        Power::PluggedIn => Some("plugged in"),
        Power::OnBattery | Power::Unknown => None,
    };
    let Some(p) = b.percent else {
        return match state {
            Some(state) => write!(w, "Battery ({state})"),
            None => w.write_str("Battery status unavailable"),
        };
    };
    write!(w, "Battery {}%", p.min(100))?;
    match (state, b.power, b.secs_left) {
        (Some(state), ..) => write!(w, " ({state})"),
        (None, Power::OnBattery, Some(secs)) => {
            let (h, m) = (secs / 3600, secs % 3600 / 60);
            match (h, m) {
                (0, m) => write!(w, " ({m} min remaining)"),
                (h, 0) => write!(w, " ({h} h remaining)"),
                (h, m) => write!(w, " ({h} h {m} min remaining)"),
            }
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "status_tip_tests.rs"]
mod tests;
