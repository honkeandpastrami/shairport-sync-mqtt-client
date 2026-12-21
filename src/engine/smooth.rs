//! Smoothed figures for the web page's tiles.
//!
//! A window spans `stats_interval` (2 s by default). At that length, whole
//! frames and packets at its edges, and the moment a gauge happens to be read,
//! make most figures jump. Rates are smoothed by averaging the counter
//! differences behind them with an exponential moving average and dividing
//! the averages. Each window then counts in proportion to its own
//! denominator, and its weight follows its measured length, so any
//! `stats_interval` and any gap in `seq` work. Extremes (buffer levels) are
//! held instead. A new extreme shows at once, then fades back towards the
//! current level, because averaging a minimum would hide the dip it is for.
//!
//! Sync error, sync window, faults and health stay on the raw window.

use serde::Serialize;

use super::window::Figures;

/// Time constant of the averages and of the fade of held extremes.
pub const TAU_SECS: f64 = 30.0;

/// Weight of a new window `dt_secs` long, after `elapsed_secs` of data
/// including it. Until about one time constant has passed this is a plain
/// average of everything so far, so the first windows aren't overweighted.
fn weight(dt_secs: f64, elapsed_secs: f64) -> f64 {
    let ema = 1.0 - (-dt_secs / TAU_SECS).exp();
    ema.max(dt_secs / elapsed_secs).min(1.0)
}

/// Exponential moving averages of a numerator and a denominator.
#[derive(Debug, Default, Clone, Copy)]
struct Ratio {
    num: f64,
    den: f64,
    elapsed_secs: f64,
}

impl Ratio {
    fn push(&mut self, dt_secs: f64, num: Option<f64>, den: Option<f64>) {
        let (Some(num), Some(den)) = (num, den) else {
            return;
        };
        self.elapsed_secs += dt_secs;
        let w = weight(dt_secs, self.elapsed_secs);
        self.num += w * (num - self.num);
        self.den += w * (den - self.den);
    }

    fn value(&self) -> Option<f64> {
        (self.elapsed_secs > 0.0 && self.den != 0.0).then(|| self.num / self.den)
    }
}

/// A held minimum or maximum.
#[derive(Debug, Default, Clone, Copy)]
struct Hold {
    value: Option<f64>,
}

impl Hold {
    /// `beyond(x, held)` is true when `x` is a new extreme.
    fn push(&mut self, dt_secs: f64, x: Option<f64>, beyond: fn(f64, f64) -> bool) {
        let Some(x) = x else { return };
        self.value = Some(match self.value {
            Some(held) if !beyond(x, held) => {
                held + (1.0 - (-dt_secs / TAU_SECS).exp()) * (x - held)
            }
            _ => x,
        });
    }

    fn min(&mut self, dt_secs: f64, x: Option<f64>) {
        self.push(dt_secs, x, |x, held| x < held);
    }

    fn max(&mut self, dt_secs: f64, x: Option<f64>) {
        self.push(dt_secs, x, |x, held| x > held);
    }
}

/// What the tiles show. A figure is `None` when it has had no valid window.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Smoothed {
    pub net_correction_ppm: Option<f64>,
    pub all_correction_ppm: Option<f64>,
    pub output_fps_raw: Option<f64>,
    pub output_fps_corrected: Option<f64>,
    pub received_fps: Option<f64>,
    pub input_kbit_s: Option<f64>,
    pub silence_fraction: Option<f64>,
    pub min_dac_queue_ms: Option<f64>,
    pub min_buffer_packets: Option<f64>,
    pub max_buffer_packets: Option<f64>,
    pub min_ap2_buffer_bytes: Option<f64>,
    pub max_ap2_buffer_bytes: Option<f64>,
}

/// Smooths the windows of one session. Starts over when the session changes.
#[derive(Debug, Default)]
pub struct Smoother {
    session: Option<String>,
    net_correction: Ratio,
    all_correction: Ratio,
    output_fps_raw: Ratio,
    output_fps_corrected: Ratio,
    received_fps: Ratio,
    input_rate: Ratio,
    silence: Ratio,
    min_dac_queue_ms: Hold,
    min_buffer: Hold,
    max_buffer: Hold,
    min_ap2_buffer: Hold,
    max_ap2_buffer: Hold,
}

impl Smoother {
    pub fn push(&mut self, f: &Figures) -> Smoothed {
        if self.session.as_ref() != Some(&f.session) {
            *self = Self {
                session: Some(f.session.clone()),
                ..Self::default()
            };
        }
        let dt = f.window_secs;
        if dt > 0.0 {
            let i = &f.increments;
            let net = i.frames_inserted.zip(i.frames_deleted).map(|(a, b)| a - b);
            let all = i.frames_inserted.zip(i.frames_deleted).map(|(a, b)| a + b);
            self.net_correction.push(dt, net, i.frames_sent);
            self.all_correction.push(dt, all, i.frames_sent);
            self.output_fps_raw.push(dt, i.dac_frames, i.dac_raw_us);
            self.output_fps_corrected
                .push(dt, i.dac_frames, i.dac_corrected_us);
            self.received_fps.push(dt, i.rx_frames, i.t_us);
            self.input_rate.push(dt, i.rx_bytes, i.t_us);
            self.silence.push(dt, i.silence_frames, i.frames_sent);
            self.min_dac_queue_ms.min(dt, f.min_dac_queue_ms);
            self.min_buffer
                .min(dt, f.min_buffer_packets.map(|n| n as f64));
            self.max_buffer
                .max(dt, f.max_buffer_packets.map(|n| n as f64));
            let ap2 = f.ap2_buffer_bytes.map(|n| n as f64);
            self.min_ap2_buffer.min(dt, ap2);
            self.max_ap2_buffer.max(dt, ap2);
        }
        self.smoothed()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    fn smoothed(&self) -> Smoothed {
        let per_second = |r: &Ratio| r.value().map(|v| v * 1e6);
        Smoothed {
            net_correction_ppm: per_second(&self.net_correction),
            all_correction_ppm: per_second(&self.all_correction),
            output_fps_raw: per_second(&self.output_fps_raw),
            output_fps_corrected: per_second(&self.output_fps_corrected),
            received_fps: per_second(&self.received_fps),
            input_kbit_s: self.input_rate.value().map(|v| v * 8.0 * 1e3),
            silence_fraction: self.silence.value(),
            min_dac_queue_ms: self.min_dac_queue_ms.value,
            min_buffer_packets: self.min_buffer.value,
            max_buffer_packets: self.max_buffer.value,
            min_ap2_buffer_bytes: self.min_ap2_buffer.value,
            max_ap2_buffer_bytes: self.max_ap2_buffer.value,
        }
    }
}

#[cfg(test)]
mod tests {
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
        let s = &run("Classic", 1, |_, _| {})[0];
        close(s.net_correction_ppm, 20.0 / 96_000.0 * 1e6, 1e-9);
        close(s.output_fps_raw, 48_000.0, 1e-9);
        close(s.received_fps, 44_100.0, 1e-9);
        close(s.input_kbit_s, 256.0, 1e-9);
        close(s.min_dac_queue_ms, 100.0, 1e-9);
    }

    #[test]
    fn quantized_corrections_average_out() {
        // A drift of 2 frames per window, corrected in whole bursts of 4
        // every other window. Raw windows swing between 0 and 42 ppm.
        let a = base();
        let all = run("Classic", 60, |k, b| {
            let p = &mut b.processing;
            p.frames_inserted = a
                .processing
                .frames_inserted
                .map(|x| x + 4 * (k as u64).div_ceil(2));
            p.frames_deleted = a.processing.frames_deleted;
        });
        close(all[59].net_correction_ppm, 2.0 / 96_000.0 * 1e6, 1.0);
        close(all[59].all_correction_ppm, 2.0 / 96_000.0 * 1e6, 1.0);
    }

    #[test]
    fn a_dip_shows_at_once_then_fades() {
        let all = run("Classic", 40, |k, b| {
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
        let all = run("Classic", 3, |k, b| {
            if k == 2 {
                b.input.buffer_packets = Some(400);
            }
        });
        close(all[1].max_buffer_packets, 400.0, 1e-9);
        close(all[1].min_buffer_packets, 200.0, 1e-9);
    }

    #[test]
    fn invalid_output_windows_are_skipped() {
        let all = run("Classic", 3, |k, b| {
            if k == 2 {
                // A break: this window's output rate would be meaningless.
                b.output.output_breaks = b.output.output_breaks.map(|x| x + 1);
                b.output.dac_frames = b.output.dac_frames.map(|x| x + 1_000_000);
            }
        });
        close(all[1].output_fps_raw, 48_000.0, 1e-9);
        close(all[2].output_fps_raw, 48_000.0, 1e-9);
    }

    #[test]
    fn session_change_starts_over() {
        let a = base();
        let f = formats("Classic", &a.session);
        let mut windows = WindowTracker::default();
        let mut smoother = Smoother::default();
        windows.push(a.clone(), &f);
        let mut b = next(&a);
        b.output.dac_queue_frames = Some(480);
        smoother.push(&windows.push(b.clone(), &f).unwrap());

        let mut c = next(&b);
        c.session = "0123456789abcdef".into();
        let f2 = formats("Classic", &c.session);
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
}
