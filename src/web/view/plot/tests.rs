use std::time::Instant;

use super::*;

fn point(ts: f64, v: Option<f64>) -> Point {
    Point {
        at: Instant::now(),
        ts,
        sync_error_ms: v,
        min_dac_queue_ms: None,
        max_dac_queue_ms: None,
        level: None,
        faults: 0,
    }
}

#[test]
fn scales_to_min_bound_and_breaks_on_gaps() {
    let pts = [
        point(0.0, Some(1.0)),
        point(300.0, Some(-1.0)),
        point(400.0, None),
        point(600.0, Some(0.0)),
    ];
    let svg = plot(&pts, 600).into_string();
    // ±2 ms bound: 1 ms is 28 units above the centre.
    assert!(svg.contains(r#"points="0.0,32.0 160.0,88.0""#), "{svg}");
    assert!(svg.contains(r#"points="320.0,60.0 320.0,60.0""#), "{svg}");
    assert!(svg.contains("latest 0.0 ms, between \u{2212}1.0 and 1.0 ms"));
    assert!(svg.contains("over the last 10 minutes"));
    assert!(
        svg.contains(">2 ms late</span>") && svg.contains(">0 ms</span>"),
        "{svg}"
    );
    assert!(svg.contains("10 min ago"), "{svg}");
}

#[test]
fn nice_bounds() {
    assert_eq!(nice(2.0), 2.0);
    assert_eq!(nice(2.1), 5.0);
    assert_eq!(nice(7.0), 10.0);
    assert_eq!(nice(10.0), 10.0);
    assert_eq!(nice(11.0), 20.0);
    assert_eq!(nice(140.0), 200.0);
}

#[test]
fn large_values_widen_the_scale() {
    let pts = [point(0.0, Some(11.0)), point(1.0, Some(-11.0))];
    let svg = plot(&pts, 600).into_string();
    // 11 ms rounds up to a ±20 ms bound: 11 ms is 30.8 units above the centre.
    assert!(svg.contains(r#"points="319.5,29.2 320.0,90.8""#), "{svg}");
    assert!(
        svg.contains(">20 ms late</span>") && svg.contains(">20 ms early</span>"),
        "{svg}"
    );
}

#[test]
fn empty() {
    let svg = plot(&[], 600).into_string();
    assert!(svg.contains("no data yet"));
    assert!(!svg.contains("polyline"));
}

fn queue_point(ts: f64, queue: Option<(f64, f64)>, faults: u64) -> Point {
    Point {
        min_dac_queue_ms: queue.map(|q| q.0),
        max_dac_queue_ms: queue.map(|q| q.1),
        faults,
        ..point(ts, Some(0.0))
    }
}

#[test]
fn dac_queue_band_and_fault_ticks() {
    let pts = [
        queue_point(0.0, Some((100.0, 120.0)), 0),
        queue_point(300.0, Some((40.0, 120.0)), 0),
        queue_point(400.0, None, 0),
        queue_point(600.0, Some((0.0, 10.0)), 2),
    ];
    let svg = plot(&pts, 600).into_string();
    // 120 ms rounds the axis up to 200 ms. 0 ms sits on the bottom gridline at 116.
    assert!(
        svg.contains(">200 ms</span>") && svg.contains(">0 ms</span>"),
        "{svg}"
    );
    // The low line, broken at the gap.
    assert!(
        svg.contains(r#"class="queue-line" points="0.0,60.0 160.0,93.6""#),
        "{svg}"
    );
    assert!(
        svg.contains(r#"class="queue-line" points="320.0,116.0 320.0,116.0""#),
        "{svg}"
    );
    // The band: highs forward, lows back. A lone point has no band.
    assert!(
        svg.contains(r#"class="queue-band" points="0.0,48.8 160.0,48.8 160.0,93.6 0.0,60.0""#),
        "{svg}"
    );
    assert_eq!(svg.matches("queue-band").count(), 1, "{svg}");
    // One tick for the window with faults, on the baseline.
    assert_eq!(svg.matches(r#"class="fault""#).count(), 1, "{svg}");
    assert!(
        svg.contains(r#"x1="320.0" y1="104" x2="320.0" y2="116""#),
        "{svg}"
    );
    assert!(svg.contains("Lowest DAC queue 0 ms. 2 dropouts"), "{svg}");
}

#[test]
fn queue_axis_has_a_floor() {
    let pts = [queue_point(0.0, Some((1.0, 3.0)), 0)];
    let svg = plot(&pts, 600).into_string();
    assert!(svg.contains(">20 ms</span>"), "{svg}");
}
