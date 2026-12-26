use std::time::Duration;

use super::*;

#[test]
fn ignores_pauses_and_odd_gaps() {
    let mut i = Interval::default();
    let mut now = Instant::now();
    let mut after = |i: &mut Interval, secs: f64| {
        now += Duration::from_secs_f64(secs);
        i.arrived(now)
    };
    assert_eq!(after(&mut i, 2.0), None);
    assert_eq!(i.secs(), None);
    assert_eq!(after(&mut i, 2.0), Some(2.0));
    assert_eq!(i.secs(), None);
    assert_eq!(after(&mut i, 2.0), Some(2.0));
    i.pause();
    assert_eq!(after(&mut i, 600.0), Some(2.0), "the pause doesn't count");
    after(&mut i, 3.9);
    after(&mut i, 0.1);
    after(&mut i, 2.0);
    assert_eq!(i.secs(), Some(2.0));
}

/// A session's last message covers only its rest.
#[test]
fn one_short_gap_is_not_the_interval() {
    let mut i = Interval::default();
    let t0 = Instant::now();
    i.arrived(t0);
    i.arrived(t0 + Duration::from_millis(100));
    assert_eq!(i.secs(), None);
    i.arrived(t0 + Duration::from_millis(2100));
    assert_eq!(i.secs(), Some(2.0));
}
