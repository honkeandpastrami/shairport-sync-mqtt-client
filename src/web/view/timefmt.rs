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
mod tests {
    use super::*;

    fn tz() -> TimeZone {
        TimeZone::get("Europe/Madrid").unwrap()
    }

    /// 2026-12-20 20:57:00 in Madrid (UTC+1).
    const NOW: f64 = 1_797_796_620.0;

    #[test]
    fn relative_rules() {
        assert_eq!(relative(NOW - 9.0, NOW, &tz()), "9 s ago");
        assert_eq!(relative(NOW - 59.9, NOW, &tz()), "59 s ago");
        assert_eq!(relative(NOW - 60.0, NOW, &tz()), "1 min ago");
        assert_eq!(relative(NOW - 3599.0, NOW, &tz()), "59 min ago");
        assert_eq!(relative(NOW - 3600.0, NOW, &tz()), "19:57");
        assert_eq!(
            relative(NOW + 5.0, NOW, &tz()),
            "0 s ago",
            "clock skew clamps"
        );
    }

    #[test]
    fn days() {
        assert_eq!(clock(NOW, &tz()), "20:57");
        assert_eq!(event_time(NOW - 600.0, NOW, &tz()), "20:47");
        assert_eq!(event_time(NOW - 86_400.0, NOW, &tz()), "Yesterday");
        assert_eq!(event_time(NOW - 2.0 * 86_400.0, NOW, &tz()), "Dec 18");
        assert_eq!(event_time(NOW - 30.0 * 86_400.0, NOW, &tz()), "Nov 20");
        assert_eq!(
            event_time(NOW - 365.0 * 86_400.0, NOW, &tz()),
            "Dec 20, 2025"
        );
        assert_eq!(moment(NOW - 86_400.0, NOW, &tz()), "Yesterday 20:57");
        assert_eq!(relative(NOW - 22.0 * 3600.0, NOW, &tz()), "Yesterday 22:57");
    }
}
