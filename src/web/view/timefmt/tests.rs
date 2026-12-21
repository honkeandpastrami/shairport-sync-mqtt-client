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
