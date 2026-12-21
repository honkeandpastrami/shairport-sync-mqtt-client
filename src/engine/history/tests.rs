use super::*;

fn point(at: Instant, faults: u64) -> Point {
    Point {
        at,
        ts: 0.0,
        sync_error_ms: Some(0.1),
        min_dac_queue_ms: None,
        max_dac_queue_ms: None,
        level: Some(Level::Clean),
        faults,
    }
}

#[test]
fn keeps_the_span_and_sums_faults() {
    let t0 = Instant::now();
    let mut h = History::new(Duration::from_secs(10));
    h.push(point(t0, 1));
    h.push(point(t0 + Duration::from_secs(5), 2));
    assert_eq!(h.faults(), 3);
    h.push(point(t0 + Duration::from_secs(11), 0));
    assert_eq!(h.points().count(), 2);
    assert_eq!(h.faults(), 2);
    h.trim(t0 + Duration::from_secs(30));
    assert_eq!(h.points().count(), 0);
}

#[test]
fn clear_empties() {
    let mut h = History::new(Duration::from_secs(10));
    h.push(point(Instant::now(), 1));
    h.clear();
    assert_eq!(h.faults(), 0);
}
