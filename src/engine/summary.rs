//! Figures from a player that publishes ready-made statistics
//! (docs/MQTT-SUMMARY.md).
//!
//! It averages over its own interval, so there is nothing to compute but the
//! faults since the previous message, from totals that start at 0 with each
//! play session. Messages carry no time or session, so the length of a window
//! is measured from their arrival.

use std::collections::VecDeque;
use std::time::Instant;

use super::window::{Faults, Figures, Increments};
use crate::model::{InputCount, PlayerStatistics, ReceiverStatistics, StreamType};

/// Gaps remembered to measure the interval.
const GAPS: usize = 5;

#[derive(Debug, Default)]
pub struct SummaryTracker {
    /// Play sessions seen. Stands in for a session identifier.
    session: u64,
    previous: Option<(PlayerStatistics, Option<ReceiverStatistics>)>,
    receiver: Option<ReceiverStatistics>,
    input: InputCount,
    /// `input` at the previous message.
    input_before: InputCount,
    last_at: Option<Instant>,
    /// Seconds between messages during uninterrupted play, newest last.
    gaps: VecDeque<f64>,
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
        self.pause();
    }

    /// The player connected. It may have restarted with another interval, or
    /// with statistics off.
    pub fn on_online(&mut self) {
        self.on_play_start();
        self.gaps.clear();
    }

    /// Play was interrupted: the time to the next message is not a window.
    pub fn pause(&mut self) {
        self.last_at = None;
    }

    pub fn session(&self) -> String {
        self.session.to_string()
    }

    /// Seconds between messages, once two have arrived. The median, so that
    /// neither a delayed nor a lost message changes it.
    pub fn interval_secs(&self) -> Option<f64> {
        let mut gaps: Vec<f64> = self.gaps.iter().copied().collect();
        gaps.sort_by(f64::total_cmp);
        gaps.get(gaps.len().checked_sub(1)? / 2).copied()
    }

    /// The first message of a play session is only the baseline, as with
    /// `stats`: it covers the start of play, which is never in sync.
    pub fn push(
        &mut self,
        p: PlayerStatistics,
        stream_type: Option<StreamType>,
        now: Instant,
    ) -> Option<Figures> {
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
        let input_kbit_s = self.input_kbit_s();
        let receiver = self.receiver;
        let (before, receiver_before) = self.previous.replace((p, receiver))?;

        let d = |total: fn(&ReceiverStatistics) -> u64| {
            total(receiver.as_ref()?).checked_sub(total(receiver_before.as_ref()?))
        };
        let missing_packets = d(|r| r.missing);
        let (Some(underruns), Some(resyncs)) = (
            p.underruns.checked_sub(before.underruns),
            p.resyncs.checked_sub(before.resyncs),
        ) else {
            // A play session whose start was missed.
            self.session += 1;
            return None;
        };

        let window_secs = gap.or(self.interval_secs()).unwrap_or(0.0);
        Some(Figures {
            session: self.session(),
            stream_type,
            window_secs,
            avg_sync_error_ms: p.sync_error_ms,
            sync_window_ms: None,
            net_correction_ppm: None,
            all_correction_ppm: Some(p.corrections_ppm),
            output_fps_raw: None,
            output_fps_corrected: None,
            received_fps: None,
            input_kbit_s,
            silence_fraction: None,
            missing_packets,
            late_packets: None,
            too_late_packets: d(|r| r.too_late),
            resend_requests: d(|r| r.retries),
            faults: Faults {
                missing_packets,
                resyncs: Some(resyncs),
                late_frame_drops: None,
                output_breaks: Some(underruns),
            },
            min_dac_queue_frames: None,
            min_dac_queue_ms: p.dac_queue_ms,
            max_dac_queue_ms: None,
            min_buffer_packets: None,
            max_buffer_packets: None,
            min_buffer_ms: Some(p.input_buffer_ms),
            ap2_buffer_bytes: None,
            output_rate: None,
            source_rate: None,
            // Seconds in place of frames. Only the ratio of the two counts.
            increments: Increments {
                frames_corrected: Some(p.corrections_ppm / 1e6 * window_secs),
                frames_sent: Some(window_secs),
                ..Increments::default()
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
