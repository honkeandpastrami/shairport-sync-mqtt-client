use super::*;
use crate::engine::window::WindowTracker;
use crate::engine::window::tests::{base, formats, next};
use crate::model::Stats;

/// Feeds `n` windows, `edit(k, message)` changing the k-th message.
fn run(stream: &str, n: usize, edit: impl Fn(usize, &mut Stats)) -> Vec<Smoothed> {
    let a = base();
    let f = formats(stream, &a.session);
    let mut windows = WindowTracker::default();
    let mut smoother = Smoother::default();
    windows.push(a.clone(), &f);
    let mut prev = a;
    (1..=n)
        .map(|k| {
            let mut b = next(&prev);
            edit(k, &mut b);
            let figures = windows.push(b.clone(), &f).expect("comparable");
            prev = b;
            smoother.push(&figures)
        })
        .collect()
}

fn close(v: Option<f64>, expected: f64, tolerance: f64) {
    let v = v.expect("figure present");
    assert!((v - expected).abs() <= tolerance, "{v} != {expected}");
}

#[test]
fn first_window_is_the_raw_figure() {
    let s = &run("ALAC", 1, |_, _| {})[0];
    close(s.corrections_ppm, 40.0 / 96_000.0 * 1e6, 1e-9);
    close(s.min_input_kbit_s, 256.0, 1e-9);
    close(s.max_input_kbit_s, 256.0, 1e-9);
    close(s.min_dac_queue_ms, 100.0, 1e-9);
}

#[test]
fn quantized_corrections_average_out() {
    // A drift of 2 frames per window, corrected in whole bursts of 4
    // every other window. Raw windows swing between 0 and 42 ppm.
    let a = base();
    let all = run("ALAC", 60, |k, b| {
        let p = &mut b.processing;
        p.frames_inserted = a
            .processing
            .frames_inserted
            .map(|x| x + 4 * (k as u64).div_ceil(2));
        p.frames_deleted = a.processing.frames_deleted;
    });
    close(all[59].corrections_ppm, 2.0 / 96_000.0 * 1e6, 1.0);
}

#[test]
fn a_dip_shows_at_once_then_fades() {
    let all = run("ALAC", 40, |k, b| {
        if k == 5 {
            b.output.dac_queue_frames = Some(480); // 10 ms
        }
    });
    close(all[4].min_dac_queue_ms, 10.0, 1e-9);
    // The dip is in two windows (the minimum of both ends). About one
    // time constant after the second, 63% of the way back to 100 ms.
    let after = all[5 + 15].min_dac_queue_ms.unwrap();
    assert!((60.0..75.0).contains(&after), "{after}");
    assert!(all[39].min_dac_queue_ms.unwrap() > 85.0);
}

#[test]
fn a_rise_shows_at_once_for_maxima() {
    let all = run("ALAC", 3, |k, b| {
        if k == 2 {
            b.input.rx_bytes = b.input.rx_bytes.map(|x| x + 64_000);
        }
    });
    close(all[1].max_input_kbit_s, 512.0, 1e-9);
    close(all[1].min_input_kbit_s, 256.0, 40.0);
}

#[test]
fn session_change_starts_over() {
    let a = base();
    let f = formats("ALAC", &a.session);
    let mut windows = WindowTracker::default();
    let mut smoother = Smoother::default();
    windows.push(a.clone(), &f);
    let mut b = next(&a);
    b.output.dac_queue_frames = Some(480);
    smoother.push(&windows.push(b.clone(), &f).unwrap());

    let mut c = next(&b);
    c.session = "0123456789abcdef".into();
    let f2 = formats("ALAC", &c.session);
    windows.push(c.clone(), &f2);
    let s = smoother.push(&windows.push(next(&c), &f2).unwrap());
    close(s.min_dac_queue_ms, 100.0, 1e-9);
}

#[test]
fn weight_is_a_plain_average_at_first() {
    assert_eq!(weight(2.0, 2.0), 1.0);
    assert!((weight(2.0, 4.0) - 0.5).abs() < 1e-12);
    let late = weight(2.0, 600.0);
    assert!((late - (1.0 - (-2.0f64 / 30.0).exp())).abs() < 1e-12);
}
