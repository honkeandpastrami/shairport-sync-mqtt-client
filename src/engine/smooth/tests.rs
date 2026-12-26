use super::*;
use crate::engine::window::Faults;

/// A typical window of 2 s.
fn window() -> Figures {
    Figures {
        session: 1,
        window_secs: 2.0,
        sync_error_ms: Some(0.1),
        corrections_ppm: Some(400.0),
        input_kbit_s: Some(256.0),
        min_dac_queue_ms: Some(100.0),
        min_buffer_ms: Some(1600.0),
        faults: Faults::default(),
    }
}

/// Feeds `n` windows, `edit(k, window)` changing the k-th.
fn run(n: usize, edit: impl Fn(usize, &mut Figures)) -> Vec<Smoothed> {
    let mut smoother = Smoother::default();
    (1..=n)
        .map(|k| {
            let mut f = window();
            edit(k, &mut f);
            smoother.push(&f)
        })
        .collect()
}

fn close(v: Option<f64>, expected: f64, tolerance: f64) {
    let v = v.expect("figure present");
    assert!((v - expected).abs() <= tolerance, "{v} != {expected}");
}

#[test]
fn first_window_is_the_raw_figure() {
    let s = &run(1, |_, _| {})[0];
    close(s.corrections_ppm, 400.0, 1e-9);
    close(s.min_input_kbit_s, 256.0, 1e-9);
    close(s.max_input_kbit_s, 256.0, 1e-9);
    close(s.min_dac_queue_ms, 100.0, 1e-9);
}

#[test]
fn quantized_corrections_average_out() {
    // Corrected in whole bursts every other window.
    let all = run(60, |k, f| {
        f.corrections_ppm = Some(if k % 2 == 1 { 42.0 } else { 0.0 });
    });
    close(all[59].corrections_ppm, 21.0, 1.0);
}

#[test]
fn a_dip_shows_at_once_then_fades() {
    let all = run(40, |k, f| {
        if k == 5 {
            f.min_dac_queue_ms = Some(10.0);
        }
    });
    close(all[4].min_dac_queue_ms, 10.0, 1e-9);
    // About one time constant later, 63% of the way back to 100 ms.
    let after = all[4 + 15].min_dac_queue_ms.unwrap();
    assert!((60.0..75.0).contains(&after), "{after}");
    assert!(all[39].min_dac_queue_ms.unwrap() > 85.0);
}

#[test]
fn a_rise_shows_at_once_for_maxima() {
    let all = run(3, |k, f| {
        if k == 2 {
            f.input_kbit_s = Some(512.0);
        }
    });
    close(all[1].max_input_kbit_s, 512.0, 1e-9);
    close(all[1].min_input_kbit_s, 256.0, 40.0);
}

#[test]
fn session_change_starts_over() {
    let all = run(2, |k, f| {
        f.session = k as u64;
        if k == 1 {
            f.min_dac_queue_ms = Some(10.0);
        }
    });
    close(all[1].min_dac_queue_ms, 100.0, 1e-9);
}

#[test]
fn weight_is_a_plain_average_at_first() {
    assert_eq!(weight(2.0, 2.0), 1.0);
    assert!((weight(2.0, 4.0) - 0.5).abs() < 1e-12);
    let late = weight(2.0, 600.0);
    assert!((late - (1.0 - (-2.0f64 / 30.0).exp())).abs() < 1e-12);
}
