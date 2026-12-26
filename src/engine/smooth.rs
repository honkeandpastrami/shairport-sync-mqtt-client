//! Smoothed figures for the web page's tiles.
//!
//! A window spans the player's statistics interval, usually a few seconds. At
//! that length, whole frames and packets at its edges, and the moment a gauge
//! happens to be read, make most figures jump. Corrections are smoothed with
//! an exponential moving average whose weight follows the measured length of
//! the window. Extremes (buffer levels, input bitrate) are held instead. A new
//! extreme shows at once, then fades back towards the current level, because
//! averaging a minimum would hide the dip it is for.
//!
//! Sync error, faults and health stay on the raw window.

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

/// Exponential moving average.
#[derive(Debug, Default, Clone, Copy)]
struct Average {
    value: f64,
    elapsed_secs: f64,
}

impl Average {
    fn push(&mut self, dt_secs: f64, x: Option<f64>) {
        let Some(x) = x else { return };
        self.elapsed_secs += dt_secs;
        self.value += weight(dt_secs, self.elapsed_secs) * (x - self.value);
    }

    fn value(&self) -> Option<f64> {
        (self.elapsed_secs > 0.0).then_some(self.value)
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
    pub corrections_ppm: Option<f64>,
    pub min_input_kbit_s: Option<f64>,
    pub max_input_kbit_s: Option<f64>,
    pub min_dac_queue_ms: Option<f64>,
    pub min_buffer_ms: Option<f64>,
}

/// Smooths the windows of one session. Starts over when the session changes.
#[derive(Debug, Default)]
pub struct Smoother {
    session: Option<String>,
    corrections: Average,
    min_input_rate: Hold,
    max_input_rate: Hold,
    min_dac_queue_ms: Hold,
    min_buffer_ms: Hold,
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
            self.corrections.push(dt, f.corrections_ppm);
            self.min_input_rate.min(dt, f.input_kbit_s);
            self.max_input_rate.max(dt, f.input_kbit_s);
            self.min_dac_queue_ms.min(dt, f.min_dac_queue_ms);
            self.min_buffer_ms.min(dt, f.min_buffer_ms);
        }
        Smoothed {
            corrections_ppm: self.corrections.value(),
            min_input_kbit_s: self.min_input_rate.value,
            max_input_kbit_s: self.max_input_rate.value,
            min_dac_queue_ms: self.min_dac_queue_ms.value,
            min_buffer_ms: self.min_buffer_ms.value,
        }
    }
}

#[cfg(test)]
mod tests;
