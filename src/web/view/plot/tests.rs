use std::time::Instant;

use super::*;

fn point(ts: f64, v: Option<f64>) -> Point {
    Point {
        at: Instant::now(),
        ts,
        sync_error_ms: v,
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
    // ±2 ms bound: 1 ms is 18 units above the centre.
    assert!(svg.contains(r#"points="0.0,22.0 160.0,58.0""#), "{svg}");
    assert!(svg.contains(r#"points="320.0,40.0 320.0,40.0""#), "{svg}");
    assert!(svg.contains("latest 0.0 ms, between \u{2212}1.0 and 1.0 ms"));
    assert!(svg.contains("over the last 10 minutes"));
    assert!(
        svg.contains(">2 ms late</span>") && svg.contains(">0</span>"),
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
    // 11 ms rounds up to a ±20 ms bound: 11 ms is 19.8 units above the centre.
    assert!(svg.contains(r#"points="319.5,20.2 320.0,59.8""#), "{svg}");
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
