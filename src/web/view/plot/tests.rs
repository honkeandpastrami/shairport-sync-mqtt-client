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
    let svg = plot(&pts, 600, pts[pts.len() - 1].ts).into_string();
    // ±2 ms bound: 1 ms is 28 units above the centre.
    assert!(svg.contains(r#"points="0.0,32.0 160.0,88.0""#), "{svg}");
    assert!(svg.contains(r#"points="320.0,60.0 320.0,60.0""#), "{svg}");
    assert!(svg.contains("latest 0.0 ms, between \u{2212}1.0 and 1.0 ms"));
    assert!(svg.contains("over the last 10 minutes"));
    assert!(
        svg.contains(">2 ms<br>late</span>") && svg.contains(">0 ms</span>"),
        "{svg}"
    );
    assert!(svg.contains("10 min ago"), "{svg}");
}

#[test]
fn nice_bounds() {
    assert_eq!(nice(2.0), 2.0);
    assert_eq!(nice(2.1), 2.5);
    assert_eq!(nice(2.6), 3.0);
    assert_eq!(nice(7.0), 7.0);
    assert_eq!(nice(8.1), 8.5);
    assert_eq!(nice(9.9), 10.0);
    assert_eq!(nice(10.0), 10.0);
    assert_eq!(nice(11.0), 15.0);
    assert_eq!(nice(140.0), 150.0);
}

#[test]
fn large_values_widen_the_scale() {
    let pts = [point(0.0, Some(11.0)), point(1.0, Some(-11.0))];
    let svg = plot(&pts, 600, pts[pts.len() - 1].ts).into_string();
    // 11 ms rounds up to a ±15 ms bound: 11 ms is 41.1 units above the centre.
    assert!(svg.contains(r#"points="319.5,18.9 320.0,101.1""#), "{svg}");
    assert!(
        svg.contains(">15 ms<br>late</span>") && svg.contains(">15 ms<br>early</span>"),
        "{svg}"
    );
}

#[test]
fn just_past_a_step_barely_widens_the_scale() {
    let pts = [Point {
        sync_error_ms: Some(2.1),
        ..queue_point(0.0, Some((15.0, 21.0)), 0)
    }];
    let svg = plot(&pts, 600, pts[pts.len() - 1].ts).into_string();
    for label in ["2.5 ms<br>late", "2.5 ms<br>early", "25 ms", "12.5 ms"] {
        assert!(svg.contains(&format!(">{label}</span>")), "{label}: {svg}");
    }
}

#[test]
fn empty() {
    let svg = plot(&[], 600, 0.0).into_string();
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
    let svg = plot(&pts, 600, pts[pts.len() - 1].ts).into_string();
    // 120 ms rounds the axis up to 150 ms. 0 ms sits on the bottom gridline at 116.
    assert!(
        svg.contains(">150 ms</span>") && svg.contains(">0 ms</span>"),
        "{svg}"
    );
    // The low line, broken at the gap.
    assert!(
        svg.contains(r#"class="queue-line" points="0.0,41.3 160.0,86.1""#),
        "{svg}"
    );
    assert!(
        svg.contains(r#"class="queue-line" points="320.0,116.0 320.0,116.0""#),
        "{svg}"
    );
    // The band: highs forward, lows back. A lone point has no band.
    assert!(
        svg.contains(r#"class="queue-band" points="0.0,26.4 160.0,26.4 160.0,86.1 0.0,41.3""#),
        "{svg}"
    );
    assert_eq!(svg.matches("queue-band").count(), 1, "{svg}");
    assert!(svg.contains(">DAC queue</span>"), "{svg}");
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
    let svg = plot(&pts, 600, pts[pts.len() - 1].ts).into_string();
    assert!(svg.contains(">20 ms</span>"), "{svg}");
}

#[test]
fn time_axis_moves_on_while_nothing_plays() {
    let pts = [point(0.0, Some(1.0)), point(300.0, Some(1.0))];
    let at = |now| plot(&pts, 600, now).into_string();
    // 300 s after the last point, the line ends halfway.
    assert!(at(600.0).contains(r#"points="0.0,32.0 160.0,32.0""#));
    // It moves in 10 s steps, so an idle page isn't updated every second.
    assert_eq!(at(600.0), at(609.0));
    assert_ne!(at(600.0), at(610.0));
}

#[test]
fn queue_without_a_high_is_a_line_only() {
    let low = |ts, ms| Point {
        max_dac_queue_ms: None,
        ..queue_point(ts, Some((ms, ms)), 0)
    };
    let svg = plot(&[low(0.0, 100.0), low(600.0, 200.0)], 600, 600.0).into_string();
    assert!(svg.contains(">200 ms</span>"), "{svg}");
    assert!(
        svg.contains(r#"class="queue-line" points="0.0,60.0 320.0,4.0""#),
        "{svg}"
    );
    assert!(!svg.contains("queue-band"), "{svg}");
    assert!(svg.contains(">Min DAC queue</span>"), "{svg}");
}
