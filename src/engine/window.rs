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
    pub stream_type: StreamType,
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
    pub min_buffer_packets: Option<i64>,
    pub max_buffer_packets: Option<i64>,
    /// Buffered only; the newer message's value.
    pub ap2_buffer_bytes: Option<u64>,
    pub output_rate: u32,
    pub source_rate: u32,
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

    Figures {
        session: b.session.clone(),
        stream_type,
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
        min_dac_queue_ms: min_dac_queue_frames
            .map(|frames| frames as f64 / f64::from(output_rate) * 1000.0),
        min_buffer_packets: ai
            .buffer_packets
            .zip(bi.buffer_packets)
            .map(|(x, y)| x.min(y)),
        max_buffer_packets: ai
            .buffer_packets
            .zip(bi.buffer_packets)
            .map(|(x, y)| x.max(y)),
        ap2_buffer_bytes: match stream_type {
            StreamType::Buffered => bi.ap2_buffer_bytes,
            _ => None,
        },
        output_rate,
        source_rate,
        increments,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::{SessionOutput, SessionSource, fixtures};

    pub fn formats(stream: &str, session: &str) -> Formats {
        Formats {
            source: SessionSource::parse(
                format!("{session}/{stream}/AAC/44100/S16_LE/2").as_bytes(),
            )
            .unwrap(),
            output: SessionOutput::parse(format!("{session}/48000/S32_LE/2").as_bytes()).unwrap(),
        }
    }

    /// The MQTT-RECEIVER.md example message.
    pub fn base() -> Stats {
        Stats::parse(fixtures::STATS.as_bytes()).unwrap()
    }

    /// A message 2 s after `a` with typical increments.
    pub fn next(a: &Stats) -> Stats {
        let mut b = a.clone();
        b.seq += 1;
        b.t_us += 2_000_000;
        let i = &mut b.input;
        i.rx_frames = i.rx_frames.map(|x| x + 88_200);
        i.rx_bytes = i.rx_bytes.map(|x| x + 64_000);
        i.buffer_packets = Some(200);
        let p = &mut b.processing;
        p.sync_samples = p.sync_samples.map(|x| x + 250);
        p.sync_error_sum = p.sync_error_sum.map(|x| x + 1200);
        p.sync_window_sum_us = p.sync_window_sum_us.map(|x| x + 100_000);
        p.frames_inserted = p.frames_inserted.map(|x| x + 30);
        p.frames_deleted = p.frames_deleted.map(|x| x + 10);
        p.silence_frames = p.silence_frames.map(|x| x + 960);
        let o = &mut b.output;
        o.frames_sent = o.frames_sent.map(|x| x + 96_000);
        o.dac_frames = o.dac_frames.map(|x| x + 96_000);
        o.dac_raw_us = o.dac_raw_us.map(|x| x + 2_000_000);
        o.dac_corrected_us = o.dac_corrected_us.map(|x| x + 2_000_100);
        o.dac_queue_frames = Some(4800);
        b
    }

    fn window(stream: &str, a: &Stats, b: Stats) -> Option<Figures> {
        let f = formats(stream, &a.session);
        let mut t = WindowTracker::default();
        assert!(
            t.push(a.clone(), &f).is_none(),
            "first message is only a baseline"
        );
        t.push(b, &f)
    }

    fn close(actual: Option<f64>, expected: f64) {
        let v = actual.expect("figure present");
        assert!((v - expected).abs() < 1e-9, "{v} != {expected}");
    }

    #[test]
    fn every_formula() {
        let a = base();
        let f = window("Classic", &a, next(&a)).unwrap();
        close(Some(f.window_secs), 2.0);
        close(f.avg_sync_error_ms, 1200.0 / 250.0 / 48000.0 * 1000.0);
        close(f.sync_window_ms, 100_000.0 / 250.0 / 1000.0);
        close(f.net_correction_ppm, (30.0 - 10.0) / 96_000.0 * 1e6);
        close(f.all_correction_ppm, (30.0 + 10.0) / 96_000.0 * 1e6);
        close(f.output_fps_raw, 96_000.0 / 2_000_000.0 * 1e6);
        close(f.output_fps_corrected, 96_000.0 / 2_000_100.0 * 1e6);
        close(f.received_fps, 88_200.0 / 2_000_000.0 * 1e6);
        close(f.input_kbit_s, 64_000.0 * 8.0 / 2_000_000.0 * 1e6 / 1000.0);
        close(f.silence_fraction, 960.0 / 96_000.0);
        assert_eq!(f.missing_packets, Some(0));
        assert_eq!(f.late_packets, Some(0));
        assert_eq!(f.too_late_packets, Some(0));
        assert_eq!(f.resend_requests, Some(0));
        assert_eq!(
            f.faults,
            Faults {
                missing_packets: Some(0),
                resyncs: Some(0),
                late_frame_drops: Some(0),
                output_breaks: Some(0)
            }
        );
        assert_eq!(f.min_dac_queue_frames, Some(4800));
        close(f.min_dac_queue_ms, 100.0);
        assert_eq!(f.min_buffer_packets, Some(200));
        assert_eq!(f.max_buffer_packets, Some(220));
        assert_eq!(f.ap2_buffer_bytes, None);
        assert_eq!((f.output_rate, f.source_rate), (48000, 44100));
    }

    #[test]
    fn negative_sync_error_and_net_corrections() {
        let a = base();
        let mut b = next(&a);
        b.processing.sync_error_sum = a.processing.sync_error_sum.map(|x| x - 480);
        b.processing.frames_inserted = a.processing.frames_inserted;
        let f = window("Classic", &a, b).unwrap();
        close(f.avg_sync_error_ms, -480.0 / 250.0 / 48000.0 * 1000.0);
        close(f.net_correction_ppm, -10.0 / 96_000.0 * 1e6);
    }

    #[test]
    fn null_inputs_skip_their_figures_only() {
        let a = base();
        let mut b = next(&a);
        b.processing.sync_error_sum = None;
        b.input.rx_bytes = None;
        b.output.dac_queue_frames = None;
        b.input.missing_packets = None;
        let f = window("Classic", &a, b).unwrap();
        assert_eq!(f.avg_sync_error_ms, None);
        assert_eq!(f.input_kbit_s, None);
        assert_eq!(f.min_dac_queue_frames, None);
        assert_eq!(f.min_dac_queue_ms, None);
        assert_eq!(f.faults.missing_packets, None);
        assert!(f.sync_window_ms.is_some());
        assert!(f.received_fps.is_some());
        assert_eq!(f.faults.total(), 0);
    }

    #[test]
    fn zero_denominators_skip_figures() {
        let a = base();
        let mut b = next(&a);
        b.processing.sync_samples = a.processing.sync_samples;
        b.output.frames_sent = a.output.frames_sent;
        b.output.dac_raw_us = a.output.dac_raw_us;
        b.t_us = a.t_us;
        b.seq = a.seq + 1;
        let f = window("Classic", &a, b).unwrap();
        assert_eq!(f.avg_sync_error_ms, None);
        assert_eq!(f.sync_window_ms, None);
        assert_eq!(f.net_correction_ppm, None);
        assert_eq!(f.all_correction_ppm, None);
        assert_eq!(f.silence_fraction, None);
        assert_eq!(f.output_fps_raw, None);
        assert_eq!(f.received_fps, None);
        assert_eq!(f.input_kbit_s, None);
    }

    #[test]
    fn seq_gap_lengthens_the_window() {
        let a = base();
        let mut b = next(&next(&a));
        b.seq = a.seq + 5;
        let f = window("Classic", &a, b).unwrap();
        close(Some(f.window_secs), 4.0);
        close(f.output_fps_raw, 48_000.0);
    }

    #[test]
    fn non_increasing_seq_resets_the_baseline() {
        let a = base();
        let f = formats("Classic", &a.session);
        let mut t = WindowTracker::default();
        t.push(a.clone(), &f);
        let mut same = next(&a);
        same.seq = a.seq;
        assert!(t.push(same.clone(), &f).is_none());
        // `same` is now the baseline.
        let c = next(&same);
        let fig = t.push(c, &f).unwrap();
        close(Some(fig.window_secs), 2.0);
    }

    #[test]
    fn session_change_resets_the_baseline() {
        let a = base();
        let mut t = WindowTracker::default();
        t.push(a.clone(), &formats("Classic", &a.session));
        let mut b = next(&a);
        b.session = "0123456789abcdef".into();
        let fb = formats("Classic", &b.session);
        assert!(t.push(b.clone(), &fb).is_none());
        let fig = t.push(next(&b), &fb).unwrap();
        assert_eq!(fig.session, "0123456789abcdef");
    }

    #[test]
    fn output_break_invalidates_output_fps() {
        let a = base();
        let mut b = next(&a);
        b.output.output_breaks = Some(1);
        let f = window("Classic", &a, b.clone()).unwrap();
        assert_eq!(f.output_fps_raw, None);
        assert_eq!(f.output_fps_corrected, None);
        assert_eq!(f.faults.output_breaks, Some(1));
        assert!(f.avg_sync_error_ms.is_some());

        // The next window, without a new break, has output FPS again.
        let f = window("Classic", &b, next(&b)).unwrap();
        close(f.output_fps_raw, 48_000.0);
    }

    #[test]
    fn null_dac_frames_invalidates_output_fps() {
        let a = base();
        let mut b = next(&a);
        b.output.dac_frames = None;
        let f = window("Classic", &a, b.clone()).unwrap();
        assert_eq!(f.output_fps_raw, None);
        // Comparing against a message with null dac_frames is invalid too.
        let f = window("Classic", &b, next(&b)).unwrap();
        assert_eq!(f.output_fps_raw, None);
    }

    #[test]
    fn backend_without_break_counting_keeps_output_fps() {
        let mut a = base();
        a.output.output_breaks = None;
        let mut b = next(&a);
        b.output.output_breaks = None;
        let f = window("Classic", &a, b).unwrap();
        close(f.output_fps_raw, 48_000.0);
        assert_eq!(f.faults.output_breaks, None);
    }

    #[test]
    fn received_fps_by_stream_type() {
        let a = base();
        assert!(
            window("Classic", &a, next(&a))
                .unwrap()
                .received_fps
                .is_some()
        );
        assert!(
            window("Realtime", &a, next(&a))
                .unwrap()
                .received_fps
                .is_some()
        );
        let mut b = next(&a);
        b.input.ap2_buffer_bytes = Some(1_600_000);
        let f = window("Buffered", &a, b).unwrap();
        assert_eq!(f.received_fps, None);
        assert_eq!(f.ap2_buffer_bytes, Some(1_600_000));
        assert!(f.input_kbit_s.is_some());
    }

    #[test]
    fn ap2_buffer_only_for_buffered() {
        let a = base();
        let mut b = next(&a);
        b.input.ap2_buffer_bytes = Some(1000);
        assert_eq!(window("Classic", &a, b).unwrap().ap2_buffer_bytes, None);
    }

    #[test]
    fn audible_faults() {
        let a = base();
        let mut b = next(&a);
        b.input.missing_packets = Some(4);
        b.processing.resyncs = Some(1);
        b.processing.late_frame_drops = Some(0);
        b.output.output_breaks = Some(2);
        let f = window("Classic", &a, b).unwrap();
        assert_eq!(f.faults.missing_packets, Some(2));
        assert_eq!(f.faults.total(), 5);
        assert_eq!(
            f.faults.kinds(),
            vec!["Missing packets", "Resyncs", "Underruns"]
        );
    }
}
