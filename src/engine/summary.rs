//! Figures from `player_statistics` and `receiver_statistics`
//! (docs/player-topics.md).
//!
//! The player averages over its own interval, so there is nothing to compute
//! but the faults since the previous message, from totals that start at 0
//! with each play session.

use super::window::{Faults, Figures};
use crate::model::{InputCount, PlayerStatistics, ReceiverStatistics};

#[derive(Debug, Default)]
pub struct SummaryTracker {
    /// Play sessions seen. Stands in for a session identifier.
    session: u64,
    previous: Option<(PlayerStatistics, Option<ReceiverStatistics>)>,
    receiver: Option<ReceiverStatistics>,
    input: InputCount,
    /// `input` at the previous message.
    input_before: InputCount,
}

impl SummaryTracker {
    pub fn on_receiver(&mut self, r: ReceiverStatistics) {
        self.receiver = Some(r);
    }

    pub fn on_input_count(&mut self, c: InputCount) {
        self.input = c;
    }

    /// The totals start again from 0.
    pub fn on_play_start(&mut self) {
        self.session += 1;
        self.previous = None;
        self.receiver = None;
    }

    pub fn session(&self) -> String {
        self.session.to_string()
    }

    /// The first message of a play session is only the baseline, as with
    /// `stats`: it covers the start of play, which is never in sync.
    pub fn push(&mut self, p: PlayerStatistics, window_secs: f64) -> Option<Figures> {
        let input_kbit_s = self.input_kbit_s();
        let receiver = self.receiver;
        let (before, receiver_before) = self.previous.replace((p, receiver))?;
        let (Some(underruns), Some(resyncs)) = (
            p.underruns.checked_sub(before.underruns),
            p.resyncs.checked_sub(before.resyncs),
        ) else {
            // A play session whose start was missed.
            self.session += 1;
            return None;
        };
        let missing_packets = receiver
            .zip(receiver_before)
            .and_then(|(b, a)| b.missing.checked_sub(a.missing));
        Some(Figures {
            session: self.session(),
            window_secs,
            sync_error_ms: p.sync_error_ms,
            corrections_ppm: Some(p.corrections_ppm),
            input_kbit_s,
            min_dac_queue_ms: p.dac_queue_ms,
            min_buffer_ms: Some(p.input_buffer_ms),
            faults: Faults {
                missing_packets,
                resyncs: Some(resyncs),
                underruns: Some(underruns),
            },
        })
    }

    /// Bitrate of the audio received since the previous message, if any was.
    fn input_kbit_s(&mut self) -> Option<f64> {
        let (a, b) = (
            std::mem::replace(&mut self.input_before, self.input),
            self.input,
        );
        // Lower counts mean the player reset them in between.
        let (bytes, frames) = match (b.bytes.checked_sub(a.bytes), b.frames.checked_sub(a.frames)) {
            (Some(bytes), Some(frames)) if a.rate == b.rate => (bytes, frames),
            _ => (b.bytes, b.frames),
        };
        (frames > 0)
            .then(|| bytes as f64 * 8.0 * f64::from(b.rate) / frames as f64 / 1000.0)
            .filter(|&kbit_s| kbit_s > 0.0)
    }
}

#[cfg(test)]
mod tests;
