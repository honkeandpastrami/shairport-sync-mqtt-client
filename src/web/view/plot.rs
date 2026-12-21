//! Server-rendered SVG plot of the recent sync error (spec §9.4).

use maud::{Html, html};

use super::{num, zones::span_text};
use crate::engine::history::Point;

const W: f64 = 320.0;
const H: f64 = 80.0;
/// Smallest half-range of the y axis, ms, so noise doesn't look like a crisis.
const MIN_BOUND_MS: f64 = 2.0;
/// Gap between the top and bottom gridlines and the edges, in plot units.
const INSET: f64 = 4.0;

/// The smallest 1, 2 or 5 × 10^k that is at least `v`, so tick labels are round.
fn nice(v: f64) -> f64 {
    let mag = 10f64.powf(v.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|m| m * mag)
        .find(|&b| b >= v - 1e-9)
        .unwrap_or(10.0 * mag)
}

pub fn plot(points: &[Point], window_secs: u64) -> Html {
    let values: Vec<f64> = points.iter().filter_map(|p| p.sync_error_ms).collect();
    let bound = nice(values.iter().fold(MIN_BOUND_MS, |b, v| b.max(v.abs())));
    let end = points.last().map_or(0.0, |p| p.ts);
    let window = window_secs.max(1) as f64;
    let xy = |ts: f64, v: f64| {
        let x = W - (end - ts) / window * W;
        let y = H / 2.0 - v / bound * (H / 2.0 - INSET);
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
    let label = |v: f64| {
        let n = num::fixed(v.abs(), 0);
        if v > 0.0 {
            format!("+{n} ms")
        } else {
            format!("\u{2212}{n} ms")
        }
    };
    // Tick positions as a percentage of the height, for the HTML labels.
    let pct = |y: f64| format!("top: {:.2}%", y / H * 100.0);
    let (top, bottom) = (INSET, H - INSET);
    html! {
        figure.plot-frame {
            figcaption.plot-caption aria-hidden="true" { "Above 0, audio is late; below, early" }
            div.plot-body {
                div.plot-axis aria-hidden="true" {
                    span style=(pct(top)) { (label(bound)) }
                    span style=(pct(H / 2.0)) { "0" }
                    span style=(pct(bottom)) { (label(-bound)) }
                }
                svg.plot role="img" aria-label=(summary(&values, window_secs)) width="100%" height="80"
                    viewBox="0 0 320 80" preserveAspectRatio="none" {
                    line.grid x1="0" y1=(top) x2="320" y2=(top) vector-effect="non-scaling-stroke" {}
                    line.grid x1="0" y1=(bottom) x2="320" y2=(bottom) vector-effect="non-scaling-stroke" {}
                    line.zero x1="0" y1="40" x2="320" y2="40" vector-effect="non-scaling-stroke" {}
                    @for s in &segments {
                        @if s.len() == 1 {
                            polyline.series points=(format!("{} {}", s[0], s[0])) vector-effect="non-scaling-stroke" {}
                        } @else {
                            polyline.series points=(s.join(" ")) vector-effect="non-scaling-stroke" {}
                        }
                    }
                }
                div.plot-x aria-hidden="true" {
                    span { (span_text(window_secs)) " ago" }
                    span { "now" }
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
        assert!(
            svg.contains(">+2 ms</span>") && svg.contains(">0</span>"),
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
            svg.contains(">+20 ms</span>") && svg.contains(">\u{2212}20 ms</span>"),
            "{svg}"
        );
    }

    #[test]
    fn empty() {
        let svg = plot(&[], 600).into_string();
        assert!(svg.contains("no data yet"));
        assert!(!svg.contains("polyline"));
    }
}
