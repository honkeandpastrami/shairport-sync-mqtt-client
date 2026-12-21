//! Smoothed figures for the web page's tiles.
//!
//! A window spans `stats_interval` (2 s by default). At that length, whole
//! frames and packets at its edges, and the moment a gauge happens to be read,
//! make most figures jump. Rates are smoothed by averaging the counter
//! differences behind them with an exponential moving average and dividing
//! the averages. Each window then counts in proportion to its own
//! denominator, and its weight follows its measured length, so any
//! `stats_interval` and any gap in `seq` work. Extremes (buffer levels, input bitrate) are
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
    pub min_input_kbit_s: Option<f64>,
    pub max_input_kbit_s: Option<f64>,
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
    min_input_rate: Hold,
    max_input_rate: Hold,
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
            self.min_input_rate.min(dt, f.input_kbit_s);
            self.max_input_rate.max(dt, f.input_kbit_s);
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
            min_input_kbit_s: self.min_input_rate.value,
            max_input_kbit_s: self.max_input_rate.value,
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
mod tests;
