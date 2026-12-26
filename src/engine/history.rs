//! Recent sync error, DAC queue and health, for the plot (spec §6.5).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde::Serialize;

use super::health::Level;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Point {
    #[serde(skip)]
    pub at: Instant,
    /// Unix seconds.
    pub ts: f64,
    pub sync_error_ms: Option<f64>,
    /// Lowest and highest DAC queue in the window. The highest is not always
    /// known.
    pub min_dac_queue_ms: Option<f64>,
    pub max_dac_queue_ms: Option<f64>,
    pub level: Option<Level>,
    /// Audible faults in the window ending here.
    pub faults: u64,
}

#[derive(Debug)]
pub struct History {
    span: Duration,
    points: VecDeque<Point>,
}

impl History {
    pub fn new(span: Duration) -> Self {
        Self {
            span,
            points: VecDeque::new(),
        }
    }

    pub fn push(&mut self, point: Point) {
        let now = point.at;
        self.points.push_back(point);
        self.trim(now);
    }

    /// Ends the line at `at`: the points after it are not joined to those
    /// before. A gap is a point with no values. Nothing to do when no line is
    /// open.
    pub fn push_gap(&mut self, at: Instant, ts: f64) {
        let open = |p: &Point| p.sync_error_ms.is_some() || p.min_dac_queue_ms.is_some();
        if !self.points.back().is_some_and(open) {
            return;
        }
        self.push(Point {
            at,
            ts,
            sync_error_ms: None,
            min_dac_queue_ms: None,
            max_dac_queue_ms: None,
            level: None,
            faults: 0,
        });
    }

    /// Drops points older than the span.
    pub fn trim(&mut self, now: Instant) {
        while self
            .points
            .front()
            .is_some_and(|p| now.saturating_duration_since(p.at) > self.span)
        {
            self.points.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.points.clear();
    }

    pub fn points(&self) -> impl Iterator<Item = &Point> {
        self.points.iter()
    }

    /// Audible faults over the span.
    pub fn faults(&self) -> u64 {
        self.points.iter().map(|p| p.faults).sum()
    }
}

#[cfg(test)]
mod tests;
