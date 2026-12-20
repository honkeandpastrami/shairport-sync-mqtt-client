//! Server-rendered SVG plot of the recent sync error (spec §9.4).

use maud::{Html, html};

use super::num;
use crate::engine::history::Point;

const W: f64 = 320.0;
const H: f64 = 80.0;
/// Smallest half-range of the y axis, ms, so noise doesn't look like a crisis.
const MIN_BOUND_MS: f64 = 2.0;

pub fn plot(points: &[Point], window_secs: u64) -> Html {
    let values: Vec<f64> = points.iter().filter_map(|p| p.sync_error_ms).collect();
    let bound = values
        .iter()
        .fold(MIN_BOUND_MS, |b, v| b.max(v.abs() * 1.1));
    let end = points.last().map_or(0.0, |p| p.ts);
    let window = window_secs.max(1) as f64;
    let xy = |ts: f64, v: f64| {
        let x = W - (end - ts) / window * W;
        let y = H / 2.0 - v / bound * (H / 2.0 - 4.0);
        format!("{x:.1},{y:.1}")
    };
    // Contiguous runs of known values; a missing value breaks the line.
    let mut segments: Vec<Vec<String>> = vec![vec![]];
    for p in points {
        match p.sync_error_ms {
            Some(v) => segments.last_mut().expect("never empty").push(xy(p.ts, v)),
            None => segments.push(vec![]),
        }
    }
    segments.retain(|s| !s.is_empty());
    html! {
        svg.plot role="img" aria-label=(summary(&values, window_secs)) width="100%" height="80"
            viewBox="0 0 320 80" preserveAspectRatio="none" {
            line.zero x1="0" y1="40" x2="320" y2="40" vector-effect="non-scaling-stroke" {}
            @for s in &segments {
                @if s.len() == 1 {
                    polyline.series points=(format!("{} {}", s[0], s[0])) vector-effect="non-scaling-stroke" {}
                } @else {
                    polyline.series points=(s.join(" ")) vector-effect="non-scaling-stroke" {}
                }
            }
        }
    }
}

fn summary(values: &[f64], window_secs: u64) -> String {
    let span = if window_secs >= 60 {
        format!("{} minutes", window_secs / 60)
    } else {
        format!("{window_secs} seconds")
    };
    let Some(&latest) = values.last() else {
        return format!("Sync error over the last {span}: no data yet");
    };
    let (lo, hi) = values
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    format!(
        "Sync error over the last {span}: latest {} ms, between {} and {} ms",
        num::fixed(latest, 1),
        num::fixed(lo, 1),
        num::fixed(hi, 1)
    )
}

#[cfg(test)]
mod tests {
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
    }

    #[test]
    fn large_values_widen_the_scale() {
        let pts = [point(0.0, Some(10.0)), point(1.0, Some(-10.0))];
        let svg = plot(&pts, 600).into_string();
        // ±11 ms bound: 10 ms is 32.7 units above the centre.
        assert!(svg.contains(r#"points="319.5,7.3 320.0,72.7""#), "{svg}");
    }

    #[test]
    fn empty() {
        let svg = plot(&[], 600).into_string();
        assert!(svg.contains("no data yet"));
        assert!(!svg.contains("polyline"));
    }
}
