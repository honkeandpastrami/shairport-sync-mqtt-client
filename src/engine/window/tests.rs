use super::*;
use crate::model::{SessionOutput, SessionSource, fixtures};

pub fn formats(codec: &str, session: &str) -> Formats {
    Formats {
        source: SessionSource::parse(
            format!("{session}/Buffered/{codec}/44100/S16_LE/2").as_bytes(),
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
    i.rx_bytes = i.rx_bytes.map(|x| x + 64_000);
    i.buffer_packets = Some(200);
    let p = &mut b.processing;
    p.sync_samples = p.sync_samples.map(|x| x + 250);
    p.sync_error_sum = p.sync_error_sum.map(|x| x + 1200);
    p.frames_inserted = p.frames_inserted.map(|x| x + 30);
    p.frames_deleted = p.frames_deleted.map(|x| x + 10);
    let o = &mut b.output;
    o.frames_sent = o.frames_sent.map(|x| x + 96_000);
    o.dac_queue_frames = Some(4800);
    b
}

fn window(codec: &str, a: &Stats, b: Stats) -> Option<Figures> {
    let f = formats(codec, &a.session);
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
    let f = window("ALAC", &a, next(&a)).unwrap();
    close(Some(f.window_secs), 2.0);
    close(f.sync_error_ms, 1200.0 / 250.0 / 48000.0 * 1000.0);
    close(f.corrections_ppm, 40.0 / 96_000.0 * 1e6);
    close(f.input_kbit_s, 256.0);
    close(f.min_dac_queue_ms, 100.0);
    close(f.min_buffer_ms, 200.0 * 352.0 / 44.1);
    assert_eq!(f.faults.total(), 0);
    let f = window("AAC", &a, next(&a)).unwrap();
    close(f.min_buffer_ms, 200.0 * 1024.0 / 44.1);
    let f = window("OPUS", &a, next(&a)).unwrap();
    assert_eq!(f.min_buffer_ms, None, "unknown packet length");
}

#[test]
fn negative_sync_error() {
    let a = base();
    let mut b = next(&a);
    b.processing.sync_error_sum = a.processing.sync_error_sum.map(|x| x - 480);
    let f = window("ALAC", &a, b).unwrap();
    close(f.sync_error_ms, -480.0 / 250.0 / 48000.0 * 1000.0);
}

#[test]
fn null_inputs_skip_their_figures_only() {
    let a = base();
    let mut b = next(&a);
    b.processing.sync_error_sum = None;
    b.input.rx_bytes = None;
    b.output.dac_queue_frames = None;
    b.input.missing_packets = None;
    let f = window("ALAC", &a, b).unwrap();
    assert_eq!((f.sync_error_ms, f.input_kbit_s), (None, None));
    assert_eq!(f.min_dac_queue_ms, None);
    assert_eq!(f.faults.missing_packets, None);
    assert!(f.corrections_ppm.is_some() && f.min_buffer_ms.is_some());
    assert_eq!(f.faults.total(), 0);
}

#[test]
fn zero_denominators_skip_figures() {
    let a = base();
    let mut b = next(&a);
    b.processing.sync_samples = a.processing.sync_samples;
    b.output.frames_sent = a.output.frames_sent;
    b.t_us = a.t_us;
    let f = window("ALAC", &a, b).unwrap();
    assert_eq!((f.sync_error_ms, f.corrections_ppm), (None, None));
    assert_eq!(f.input_kbit_s, None);
}

#[test]
fn seq_gap_lengthens_the_window() {
    let a = base();
    let mut b = next(&next(&a));
    b.seq = a.seq + 5;
    let f = window("ALAC", &a, b).unwrap();
    close(Some(f.window_secs), 4.0);
}

#[test]
fn non_increasing_seq_resets_the_baseline() {
    let a = base();
    let f = formats("ALAC", &a.session);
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
    t.push(a.clone(), &formats("ALAC", &a.session));
    let mut b = next(&a);
    b.session = "0123456789abcdef".into();
    let fb = formats("ALAC", &b.session);
    assert!(t.push(b.clone(), &fb).is_none());
    let fig = t.push(next(&b), &fb).unwrap();
    assert_eq!(fig.session, "0123456789abcdef");
}

#[test]
fn audible_faults() {
    let a = base();
    let mut b = next(&a);
    b.input.missing_packets = Some(4);
    b.processing.resyncs = Some(1);
    b.processing.late_frame_drops = Some(1);
    b.output.output_breaks = Some(2);
    let f = window("ALAC", &a, b).unwrap();
    assert_eq!(f.faults.missing_packets, Some(2));
    assert_eq!(f.faults.resyncs, Some(2), "late drops included");
    assert_eq!(f.faults.total(), 6);
    assert_eq!(
        f.faults.kinds(),
        vec!["Missing packets", "Resyncs", "Underruns"]
    );
}
