//! Time strings, rendered on the server in its local time zone (spec §7).

use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

/// Unix seconds to a zoned time.
fn zoned(unix: f64, tz: &TimeZone) -> ZonedDateTime {
    let ts = Timestamp::from_millisecond((unix * 1000.0) as i64).unwrap_or(Timestamp::UNIX_EPOCH);
    ts.to_zoned_datetime(tz.clone())
}

/// "HH:MM".
pub fn clock(unix: f64, tz: &TimeZone) -> String {
    zoned(unix, tz).strftime("%H:%M").to_string()
}

/// The day of `unix` relative to `now`: `None` today, else "Yesterday" or a
/// short date ("Dec 18", with the year when it differs).
fn day(unix: f64, now: f64, tz: &TimeZone) -> Option<String> {
    let (t, n) = (zoned(unix, tz), zoned(now, tz));
    let (td, nd) = (t.date(), n.date());
    if td == nd {
        return None;
    }
    if nd.yesterday().ok() == Some(td) {
        return Some("Yesterday".into());
    }
    let fmt = if td.year() == nd.year() {
        "%b %-d"
    } else {
        "%b %-d, %Y"
    };
    Some(t.strftime(fmt).to_string())
}

/// "N s ago" under a minute, "N min ago" under an hour, else the time of
/// day, prefixed by the day when it is not today.
pub fn relative(unix: f64, now: f64, tz: &TimeZone) -> String {
    let secs = (now - unix).max(0.0) as u64;
    match secs {
        0..60 => format!("{secs} s ago"),
        60..3600 => format!("{} min ago", secs / 60),
        _ => moment(unix, now, tz),
    }
}

/// The time of day, prefixed by the day when it is not today:
/// "20:57", "Yesterday 20:57", "Dec 18 20:57".
pub fn moment(unix: f64, now: f64, tz: &TimeZone) -> String {
    match day(unix, now, tz) {
        None => clock(unix, tz),
        Some(d) => format!("{d} {}", clock(unix, tz)),
    }
}

/// For event lists: the time of day today, else "Yesterday" or a short date.
pub fn event_time(unix: f64, now: f64, tz: &TimeZone) -> String {
    day(unix, now, tz).unwrap_or_else(|| clock(unix, tz))
}

#[cfg(test)]
mod tests;
