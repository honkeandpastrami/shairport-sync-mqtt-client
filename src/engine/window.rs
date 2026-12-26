//! The figures the page shows, and how they are computed from the raw
//! counters in `stats` (MQTT-RECEIVER.md §5.1).
//!
//! Each `stats` message is compared with the previous accepted one. Two
//! messages are comparable when they share a session and the newer `seq` is
//! greater. Otherwise the newer one becomes the baseline.

use serde::Serialize;

use super::sessions::Formats;
use crate::model::Stats;

/// Audible faults over a window, or `None` when not known.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Faults {
    pub missing_packets: Option<u64>,
    /// Playback too far ahead or behind to correct gradually.
    pub resyncs: Option<u64>,
    /// The output device ran out of audio.
    pub underruns: Option<u64>,
}

impl Faults {
    pub fn total(&self) -> u64 {
        [self.missing_packets, self.resyncs, self.underruns]
            .into_iter()
            .flatten()
            .sum()
    }

    /// Display names of the kinds of fault present, e.g. ["Missing packets"].
    pub fn kinds(&self) -> Vec<&'static str> {
        [
            (self.missing_packets, "Missing packets"),
            (self.resyncs, "Resyncs"),
            (self.underruns, "Underruns"),
        ]
        .into_iter()
        .filter(|(n, _)| n.is_some_and(|n| n > 0))
        .map(|(_, name)| name)
        .collect()
    }
}

/// Figures for one window, the same whichever statistics the player sends. A
/// figure is `None` when an input is missing or its denominator is 0.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Figures {
    /// Session the window belongs to. Internal: never shown.
    #[serde(skip)]
    pub session: String,
    pub window_secs: f64,
    /// Average. Positive is late.
    pub sync_error_ms: Option<f64>,
    /// Frames inserted plus deleted.
    pub corrections_ppm: Option<f64>,
    pub input_kbit_s: Option<f64>,
    pub min_dac_queue_ms: Option<f64>,
    pub min_buffer_ms: Option<f64>,
    pub faults: Faults,
}

/// Holds the baseline and produces figures for each comparable message.
#[derive(Debug, Default)]
pub struct WindowTracker {
    previous: Option<Stats>,
}

impl WindowTracker {
    /// Accepts a message whose formats are known. Returns the figures if it
    /// is comparable with the previous one. Either way it becomes the
    /// baseline for the next.
    pub fn push(&mut self, stats: Stats, formats: &Formats) -> Option<Figures> {
        let figures = match &self.previous {
            Some(a) if a.session == stats.session && stats.seq > a.seq => {
                Some(compute(a, &stats, formats))
            }
            _ => None,
        };
        self.previous = Some(stats);
        figures
    }
}

fn d(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    b?.checked_sub(a?)
}

/// `num / den`, skipped when the denominator is 0.
fn ratio(num: f64, den: f64) -> Option<f64> {
    (den != 0.0).then(|| num / den)
}

fn sum(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    a.zip(b).map(|(a, b)| a + b)
}

fn compute(a: &Stats, b: &Stats, formats: &Formats) -> Figures {
    let output_rate = f64::from(formats.output.rate);
    let (ai, bi) = (&a.input, &b.input);
    let (ap, bp) = (&a.processing, &b.processing);
    let (ao, bo) = (&a.output, &b.output);

    let window_secs = b.t_us.saturating_sub(a.t_us) as f64 / 1e6;
    let sync_error = bp
        .sync_error_sum
        .zip(ap.sync_error_sum)
        .and_then(|(b, a)| b.checked_sub(a));
    let corrected = sum(
        d(ap.frames_inserted, bp.frames_inserted),
        d(ap.frames_deleted, bp.frames_deleted),
    );
    let buffer_ms = |packets: i64| {
        let frames = packets as f64 * f64::from(formats.source.frames_per_packet()?);
        Some(frames / f64::from(formats.source.rate) * 1000.0)
    };

    Figures {
        session: b.session.clone(),
        window_secs,
        sync_error_ms: sync_error
            .zip(d(ap.sync_samples, bp.sync_samples))
            .and_then(|(err, n)| ratio(err as f64, n as f64))
            .map(|frames| frames / output_rate * 1000.0),
        corrections_ppm: corrected
            .zip(d(ao.frames_sent, bo.frames_sent))
            .and_then(|(n, sent)| ratio(n as f64, sent as f64))
            .map(|r| r * 1e6),
        input_kbit_s: d(ai.rx_bytes, bi.rx_bytes)
            .and_then(|bytes| ratio(bytes as f64, window_secs))
            .map(|r| r * 8.0 / 1000.0),
        min_dac_queue_ms: ao
            .dac_queue_frames
            .zip(bo.dac_queue_frames)
            .map(|(a, b)| a.min(b) as f64 / output_rate * 1000.0),
        min_buffer_ms: ai
            .buffer_packets
            .zip(bi.buffer_packets)
            .and_then(|(a, b)| buffer_ms(a.min(b))),
        faults: Faults {
            missing_packets: d(ai.missing_packets, bi.missing_packets),
            resyncs: sum(
                d(ap.resyncs, bp.resyncs),
                d(ap.late_frame_drops, bp.late_frame_drops),
            ),
            underruns: d(ao.output_breaks, bo.output_breaks),
        },
    }
}

#[cfg(test)]
pub(crate) mod tests;
