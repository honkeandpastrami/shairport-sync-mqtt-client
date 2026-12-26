//! Statistics over comparable windows (MQTT-RECEIVER.md §5.1).
//!
//! Each `stats` message is compared with the previous accepted one. Two
//! messages are comparable when they share a session and the newer `seq` is
//! greater; otherwise the newer one becomes the baseline.

use serde::Serialize;

use super::sessions::Formats;
use crate::model::{Stats, StreamType};

/// Audible fault counts over a window: each is `d()` of its counter, or
/// `None` when a counter is null.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Faults {
    pub missing_packets: Option<u64>,
    pub resyncs: Option<u64>,
    pub late_frame_drops: Option<u64>,
    /// Output underruns.
    pub output_breaks: Option<u64>,
}

impl Faults {
    pub fn total(&self) -> u64 {
        [
            self.missing_packets,
            self.resyncs,
            self.late_frame_drops,
            self.output_breaks,
        ]
        .into_iter()
        .flatten()
        .sum()
    }

    /// Display names of the kinds of fault present, e.g. ["Missing packets"].
    pub fn kinds(&self) -> Vec<&'static str> {
        [
            (self.missing_packets, "Missing packets"),
            (self.resyncs, "Resyncs"),
            (self.late_frame_drops, "Late drops"),
            (self.output_breaks, "Underruns"),
        ]
        .into_iter()
        .filter(|(n, _)| n.is_some_and(|n| n > 0))
        .map(|(_, name)| name)
        .collect()
    }
}

/// Figures for one window. A figure is `None` when its denominator is 0, an
/// input is null, or it does not apply to the stream type.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Figures {
    /// Session the window belongs to. Internal: never shown.
    #[serde(skip)]
    pub session: String,
    pub stream_type: Option<StreamType>,
    pub window_secs: f64,
    pub avg_sync_error_ms: Option<f64>,
    pub sync_window_ms: Option<f64>,
    pub net_correction_ppm: Option<f64>,
    pub all_correction_ppm: Option<f64>,
    pub output_fps_raw: Option<f64>,
    pub output_fps_corrected: Option<f64>,
    /// Classic and Realtime only.
    pub received_fps: Option<f64>,
    pub input_kbit_s: Option<f64>,
    pub silence_fraction: Option<f64>,
    pub missing_packets: Option<u64>,
    pub late_packets: Option<u64>,
    pub too_late_packets: Option<u64>,
    pub resend_requests: Option<u64>,
    pub faults: Faults,
    pub min_dac_queue_frames: Option<u64>,
    pub min_dac_queue_ms: Option<f64>,
    pub max_dac_queue_ms: Option<f64>,
    pub min_buffer_packets: Option<i64>,
    pub max_buffer_packets: Option<i64>,
    /// `Summary` only: it reports time, not packets.
    pub min_buffer_ms: Option<f64>,
    /// Buffered only; the newer message's value.
    pub ap2_buffer_bytes: Option<u64>,
    pub output_rate: Option<u32>,
    pub source_rate: Option<u32>,
    /// The counter differences behind the figures, for smoothing.
    #[serde(skip)]
    pub increments: Increments,
}

/// Counter differences over one window, as floats. A field is `None` when an
/// input is null or the figure it feeds is not valid for this window.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Increments {
    pub t_us: Option<f64>,
    pub frames_sent: Option<f64>,
    pub frames_inserted: Option<f64>,
    pub frames_deleted: Option<f64>,
    /// Inserted plus deleted.
    pub frames_corrected: Option<f64>,
    pub silence_frames: Option<f64>,
    /// Classic and Realtime only.
    pub rx_frames: Option<f64>,
    pub rx_bytes: Option<f64>,
    /// Only when Output FPS is valid for the window.
    pub dac_frames: Option<f64>,
    pub dac_raw_us: Option<f64>,
    pub dac_corrected_us: Option<f64>,
}

/// Holds the baseline and produces figures for each comparable message.
#[derive(Debug, Default)]
pub struct WindowTracker {
    previous: Option<Stats>,
}

impl WindowTracker {
    /// Accepts a message whose formats are known; returns the figures if it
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

    pub fn reset(&mut self) {
        self.previous = None;
    }
}

fn d(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    b?.checked_sub(a?)
}

fn d_signed(a: Option<i64>, b: Option<i64>) -> Option<i64> {
    b?.checked_sub(a?)
}

/// `num / den`, skipped when the denominator is 0.
fn ratio(num: f64, den: f64) -> Option<f64> {
    (den != 0.0).then(|| num / den)
}

fn compute(a: &Stats, b: &Stats, formats: &Formats) -> Figures {
    let output_rate = formats.output.rate;
    let source_rate = formats.source.rate;
    let stream_type = formats.source.stream_type;
    let (ai, bi) = (&a.input, &b.input);
    let (ap, bp) = (&a.processing, &b.processing);
    let (ao, bo) = (&a.output, &b.output);

    let d_t_us = b.t_us.checked_sub(a.t_us);
    let d_samples = d(ap.sync_samples, bp.sync_samples);
    let d_sent = d(ao.frames_sent, bo.frames_sent);
    let d_inserted = d(ap.frames_inserted, bp.frames_inserted);
    let d_deleted = d(ap.frames_deleted, bp.frames_deleted);
    let d_breaks = d(ao.output_breaks, bo.output_breaks);

    let avg_sync_error_ms = d_signed(ap.sync_error_sum, bp.sync_error_sum)
        .zip(d_samples)
        .and_then(|(err, n)| ratio(err as f64, n as f64))
        .map(|frames| frames / f64::from(output_rate) * 1000.0);
    let sync_window_ms = d_signed(ap.sync_window_sum_us, bp.sync_window_sum_us)
        .zip(d_samples)
        .and_then(|(us, n)| ratio(us as f64, n as f64))
        .map(|us| us / 1000.0);
    let corrections = |combine: fn(f64, f64) -> f64| {
        let (ins, del, sent) = (d_inserted?, d_deleted?, d_sent?);
        ratio(combine(ins as f64, del as f64), sent as f64).map(|r| r * 1e6)
    };

    // Output FPS needs dac_frames in both messages and no output break in
    // between. A backend that does not count breaks (null) cannot rule them
    // out, but has nothing to report either, so it does not block the figure.
    let output_fps_valid = ao.dac_frames.is_some()
        && bo.dac_frames.is_some()
        && d_breaks.is_none_or(|n| n == 0)
        && (ao.output_breaks.is_none() == bo.output_breaks.is_none());
    let d_dac = d(ao.dac_frames, bo.dac_frames).filter(|_| output_fps_valid);
    let output_fps = |dt_us: Option<u64>| ratio(d_dac? as f64, dt_us? as f64).map(|r| r * 1e6);

    let per_second = |count: Option<u64>| ratio(count? as f64, d_t_us? as f64).map(|r| r * 1e6);

    let as_f64 = |x: Option<u64>| x.map(|x| x as f64);
    let d_rx_frames = match stream_type {
        StreamType::Classic | StreamType::Realtime => d(ai.rx_frames, bi.rx_frames),
        StreamType::Buffered => None,
    };
    let increments = Increments {
        t_us: as_f64(d_t_us),
        frames_sent: as_f64(d_sent),
        frames_inserted: as_f64(d_inserted),
        frames_deleted: as_f64(d_deleted),
        frames_corrected: as_f64(d_inserted.zip(d_deleted).map(|(a, b)| a + b)),
        silence_frames: as_f64(d(ap.silence_frames, bp.silence_frames)),
        rx_frames: as_f64(d_rx_frames),
        rx_bytes: as_f64(d(ai.rx_bytes, bi.rx_bytes)),
        dac_frames: as_f64(d_dac),
        dac_raw_us: as_f64(d(ao.dac_raw_us, bo.dac_raw_us)),
        dac_corrected_us: as_f64(d(ao.dac_corrected_us, bo.dac_corrected_us)),
    };

    let min_dac_queue_frames = ao
        .dac_queue_frames
        .zip(bo.dac_queue_frames)
        .map(|(x, y)| x.min(y));
    let max_dac_queue_frames = ao
        .dac_queue_frames
        .zip(bo.dac_queue_frames)
        .map(|(x, y)| x.max(y));
    let frames_ms = |frames: u64| frames as f64 / f64::from(output_rate) * 1000.0;

    Figures {
        session: b.session.clone(),
        stream_type: Some(stream_type),
        window_secs: d_t_us.map_or(0.0, |us| us as f64 / 1e6),
        avg_sync_error_ms,
        sync_window_ms,
        net_correction_ppm: corrections(|ins, del| ins - del),
        all_correction_ppm: corrections(|ins, del| ins + del),
        output_fps_raw: output_fps(d(ao.dac_raw_us, bo.dac_raw_us)),
        output_fps_corrected: output_fps(d(ao.dac_corrected_us, bo.dac_corrected_us)),
        received_fps: per_second(d_rx_frames),
        input_kbit_s: per_second(d(ai.rx_bytes, bi.rx_bytes)).map(|bytes| bytes * 8.0 / 1000.0),
        silence_fraction: d(ap.silence_frames, bp.silence_frames)
            .zip(d_sent)
            .and_then(|(s, n)| ratio(s as f64, n as f64)),
        missing_packets: d(ai.missing_packets, bi.missing_packets),
        late_packets: d(ai.late_packets, bi.late_packets),
        too_late_packets: d(ai.too_late_packets, bi.too_late_packets),
        resend_requests: d(ai.resend_requests, bi.resend_requests),
        faults: Faults {
            missing_packets: d(ai.missing_packets, bi.missing_packets),
            resyncs: d(ap.resyncs, bp.resyncs),
            late_frame_drops: d(ap.late_frame_drops, bp.late_frame_drops),
            output_breaks: d_breaks,
        },
        min_dac_queue_frames,
        min_dac_queue_ms: min_dac_queue_frames.map(frames_ms),
        max_dac_queue_ms: max_dac_queue_frames.map(frames_ms),
        min_buffer_packets: ai
            .buffer_packets
            .zip(bi.buffer_packets)
            .map(|(x, y)| x.min(y)),
        max_buffer_packets: ai
            .buffer_packets
            .zip(bi.buffer_packets)
            .map(|(x, y)| x.max(y)),
        min_buffer_ms: None,
        ap2_buffer_bytes: match stream_type {
            StreamType::Buffered => bi.ap2_buffer_bytes,
            _ => None,
        },
        output_rate: Some(output_rate),
        source_rate: Some(source_rate),
        increments,
    }
}

#[cfg(test)]
pub(crate) mod tests;
