use super::*;
use crate::model::{SessionOutput, SessionSource, fixtures};

pub fn formats(stream: &str, session: &str) -> Formats {
    Formats {
        source: SessionSource::parse(format!("{session}/{stream}/AAC/44100/S16_LE/2").as_bytes())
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
    assert!(f.max_dac_queue_ms.unwrap() >= 100.0);
    assert_eq!(f.min_buffer_packets, Some(200));
    assert_eq!(f.max_buffer_packets, Some(220));
    assert_eq!(f.ap2_buffer_bytes, None);
    assert_eq!((f.output_rate, f.source_rate), (Some(48000), Some(44100)));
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
