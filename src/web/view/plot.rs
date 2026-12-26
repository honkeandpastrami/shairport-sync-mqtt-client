//! Server-rendered SVG plot of the recent DAC queue and sync error (spec §9.4).
//!
//! One plot, two y axes sharing the time axis. The DAC queue (left) is the
//! headroom before an underrun: a band from its low to its high in each
//! window, with a line along the low. A player that reports no high has the
//! line only. Sync error (right) is centred on 0.
//! Windows with audible faults get a tick on the baseline. Colours are fixed:
//! warnings belong to the tiles and the status box, not the plot.

use maud::{Html, html};

use super::{num, zones::span_text};
use crate::engine::history::Point;

const W: f64 = 320.0;
const H: f64 = 120.0;
/// Smallest half-range of the sync error axis, ms, so noise doesn't look like a crisis.
const MIN_SYNC_BOUND_MS: f64 = 2.0;
/// Smallest top of the DAC queue axis, ms.
const MIN_QUEUE_BOUND_MS: f64 = 20.0;
/// Gap between the top and bottom gridlines and the edges, in plot units.
const INSET: f64 = 4.0;
/// How often the time axis moves while no points arrive, seconds. Moving it on
/// every tick would send the page an update a second for nothing.
const IDLE_STEP_SECS: f64 = 10.0;
/// Height of a fault tick, in plot units.
const TICK: f64 = 12.0;

/// `v` rounded up to a multiple of half its power of ten: 2.1 → 2.5, 140 → 150.
/// Close to the data, and round enough for tick labels.
fn nice(v: f64) -> f64 {
    let step = 10f64.powf(v.log10().floor()) / 2.0;
    (v / step - 1e-9).ceil() * step
}

/// A tick's number, with a decimal only when it needs one: "2", "2.5".
fn tick(v: f64) -> String {
    num::fixed(v, usize::from((v - v.round()).abs() > 1e-9))
}

/// Contiguous runs of points where `f` is known. A missing value breaks the run.
fn runs<T>(points: &[Point], f: impl Fn(&Point) -> Option<T>) -> Vec<Vec<(f64, T)>> {
    let mut runs: Vec<Vec<(f64, T)>> = vec![vec![]];
    for p in points {
        match f(p) {
            Some(v) => runs.last_mut().expect("never empty").push((p.ts, v)),
            None => runs.push(vec![]),
        }
    }
    runs.retain(|r| !r.is_empty());
    runs
}

/// A polyline's points. A single point is doubled so it still draws a dot.
fn line(xy: &[String]) -> String {
    if xy.len() == 1 {
        format!("{} {}", xy[0], xy[0])
    } else {
        xy.join(" ")
    }
}

pub fn plot(points: &[Point], window_secs: u64, now: f64) -> Html {
    let sync: Vec<f64> = points.iter().filter_map(|p| p.sync_error_ms).collect();
    let sync_bound = nice(sync.iter().fold(MIN_SYNC_BOUND_MS, |b, v| b.max(v.abs())));
    let queue_top = nice(
        points
            .iter()
            .filter_map(|p| p.max_dac_queue_ms.or(p.min_dac_queue_ms))
            .fold(MIN_QUEUE_BOUND_MS, f64::max),
    );
    let idle_end = (now / IDLE_STEP_SECS).floor() * IDLE_STEP_SECS;
    let end = points.last().map_or(idle_end, |p| p.ts.max(idle_end));
    let window = window_secs.max(1) as f64;
    let x = |ts: f64| W - (end - ts) / window * W;
    let (top, bottom) = (INSET, H - INSET);
    let y_sync = |v: f64| H / 2.0 - v / sync_bound * (H / 2.0 - INSET);
    let y_queue = |v: f64| bottom - v / queue_top * (bottom - top);
    let pt = |x: f64, y: f64| format!("{x:.1},{y:.1}");

    let sync_lines: Vec<String> = runs(points, |p| p.sync_error_ms)
        .iter()
        .map(|r| {
            line(
                &r.iter()
                    .map(|&(ts, v)| pt(x(ts), y_sync(v)))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let queue_lows: Vec<String> = runs(points, |p| p.min_dac_queue_ms)
        .iter()
        .map(|r| {
            line(
                &r.iter()
                    .map(|&(ts, lo)| pt(x(ts), y_queue(lo)))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let low_only = !queue_lows.is_empty() && points.iter().all(|p| p.max_dac_queue_ms.is_none());
    let queue_title = if low_only {
        "Min DAC queue"
    } else {
        "DAC queue"
    };
    let queue_bands: Vec<String> = runs(points, |p| p.min_dac_queue_ms.zip(p.max_dac_queue_ms))
        .iter()
        .filter(|r| r.len() > 1)
        .map(|r| {
            let highs = r.iter().map(|&(ts, (_, hi))| pt(x(ts), y_queue(hi)));
            let lows = r.iter().rev().map(|&(ts, (lo, _))| pt(x(ts), y_queue(lo)));
            highs.chain(lows).collect::<Vec<_>>().join(" ")
        })
        .collect();
    let faults: Vec<f64> = points
        .iter()
        .filter(|p| p.faults > 0)
        .map(|p| x(p.ts))
        .collect();

    // The direction goes under the number, to leave the width to the plot.
    let sync_label = |v: f64| {
        html! { (tick(v.abs())) " ms" br; (if v > 0.0 { "late" } else { "early" }) }
    };
    let queue_label = |v: f64| format!("{} ms", tick(v));
    // Tick positions as a percentage of the height, for the HTML labels.
    let pct = |y: f64| format!("top: {:.2}%", y / H * 100.0);
    html! {
        div.plot-body {
            span.label.queue aria-hidden="true" { (queue_title) }
            span.label.sync aria-hidden="true" { "Sync error" }
            div.plot-axis.queue aria-hidden="true" {
                span style=(pct(top)) { (queue_label(queue_top)) }
                span style=(pct(H / 2.0)) { (queue_label(queue_top / 2.0)) }
                span style=(pct(bottom)) { (queue_label(0.0)) }
            }
            svg.plot role="img" aria-label=(summary(points, &sync, window_secs)) width="100%" height=(H)
                viewBox=(format!("0 0 {W} {H}")) preserveAspectRatio="none" {
                line.grid x1="0" y1=(top) x2=(W) y2=(top) vector-effect="non-scaling-stroke" {}
                line.grid x1="0" y1=(bottom) x2=(W) y2=(bottom) vector-effect="non-scaling-stroke" {}
                line.zero x1="0" y1=(H / 2.0) x2=(W) y2=(H / 2.0) vector-effect="non-scaling-stroke" {}
                @for b in &queue_bands {
                    polygon.queue-band points=(b) {}
                }
                @for l in &queue_lows {
                    polyline.queue-line points=(l) vector-effect="non-scaling-stroke" {}
                }
                @for l in &sync_lines {
                    polyline.sync-line points=(l) vector-effect="non-scaling-stroke" {}
                }
                @for fx in &faults {
                    line.fault x1=(format!("{fx:.1}")) y1=(bottom - TICK) x2=(format!("{fx:.1}")) y2=(bottom) vector-effect="non-scaling-stroke" {}
                }
            }
            div.plot-axis.sync aria-hidden="true" {
                span style=(pct(top)) { (sync_label(sync_bound)) }
                span style=(pct(H / 2.0)) { "0 ms" }
                span style=(pct(bottom)) { (sync_label(-sync_bound)) }
            }
            div.plot-x aria-hidden="true" {
                span { (span_text(window_secs)) " ago" }
                span { "now" }
            }
        }
    }
}

fn summary(points: &[Point], sync: &[f64], window_secs: u64) -> String {
    let span = if window_secs >= 60 {
        format!("{} minutes", window_secs / 60)
    } else {
        format!("{window_secs} seconds")
    };
    let Some(&latest) = sync.last() else {
        return format!("DAC queue and sync error over the last {span}: no data yet");
    };
    let (lo, hi) = sync
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    let mut text = format!(
        "Sync error over the last {span}: latest {} ms, between {} and {} ms",
        num::fixed(latest, 1),
        num::fixed(lo, 1),
        num::fixed(hi, 1)
    );
    if let Some(low) = points
        .iter()
        .filter_map(|p| p.min_dac_queue_ms)
        .reduce(f64::min)
    {
        text.push_str(&format!(". Lowest DAC queue {} ms", num::fixed(low, 0)));
    }
    let faults: u64 = points.iter().map(|p| p.faults).sum();
    if faults > 0 {
        text.push_str(&format!(". {faults} dropouts"));
    }
    text
}

#[cfg(test)]
mod tests;
