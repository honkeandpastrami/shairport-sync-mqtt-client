//! How often the player sends statistics, measured from their arrival.

use std::collections::VecDeque;
use std::time::Instant;

/// Gaps remembered.
const GAPS: usize = 5;

#[derive(Debug, Default)]
pub struct Interval {
    last_at: Option<Instant>,
    /// Seconds between messages during uninterrupted play, newest last.
    gaps: VecDeque<f64>,
}

impl Interval {
    /// A message arrived. Returns the seconds since the previous one, or the
    /// usual interval when play was interrupted in between.
    pub fn arrived(&mut self, now: Instant) -> Option<f64> {
        let gap = self
            .last_at
            .replace(now)
            .map(|t| now.saturating_duration_since(t).as_secs_f64());
        if let Some(gap) = gap {
            self.gaps.push_back(gap);
            if self.gaps.len() > GAPS {
                self.gaps.pop_front();
            }
        }
        gap.or(self.secs())
    }

    /// Play was interrupted: the time to the next message is not an interval.
    pub fn pause(&mut self) {
        self.last_at = None;
    }

    /// The usual interval, known once three messages have arrived in a row. The
    /// median, so that neither a delayed nor a lost message changes it.
    pub fn secs(&self) -> Option<f64> {
        if self.gaps.len() < 2 {
            return None;
        }
        let mut gaps: Vec<f64> = self.gaps.iter().copied().collect();
        gaps.sort_by(f64::total_cmp);
        Some(gaps[gaps.len() / 2])
    }
}

#[cfg(test)]
mod tests;
