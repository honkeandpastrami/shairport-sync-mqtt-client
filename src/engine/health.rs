//! Health verdict: this service's own rule on top of the player state.

use std::time::Duration;

use serde::Serialize;

use super::state::PlayerState;
use super::window::Figures;
use crate::config;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Clean,
    Degraded,
    Faulty,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Clean => "clean",
            Self::Degraded => "degraded",
            Self::Faulty => "faulty",
        }
    }
}

/// Which rule produced the verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    ConnectionLost,
    Stalled,
    Dropouts,
    BufferLow,
    SyncErrorHigh,
    Muted,
    Clean,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Health {
    pub level: Level,
    pub cause: Cause,
    pub reason: String,
}

impl Health {
    fn new(level: Level, cause: Cause, reason: impl Into<String>) -> Self {
        Self {
            level,
            cause,
            reason: reason.into(),
        }
    }
}

pub struct HealthInputs<'a> {
    pub state: PlayerState,
    /// Time without statistics, for the STALLED reason.
    pub stats_silence: Duration,
    pub muted: bool,
    /// The latest window of the current session, if any.
    pub window: Option<&'a Figures>,
    pub thresholds: &'a config::Health,
}

/// First match wins. `None` when there is no verdict to give (IDLE,
/// UNKNOWN).
pub fn health(i: &HealthInputs) -> Option<Health> {
    match i.state {
        PlayerState::Down => {
            return Some(Health::new(
                Level::Faulty,
                Cause::ConnectionLost,
                "Connection lost",
            ));
        }
        PlayerState::Stalled => {
            let secs = i.stats_silence.as_secs();
            return Some(Health::new(
                Level::Faulty,
                Cause::Stalled,
                format!("No statistics for {secs} s"),
            ));
        }
        PlayerState::Playing => {}
        PlayerState::Idle | PlayerState::Unknown => return None,
    }
    let faults = i.window.map_or(0, |w| w.faults.total());
    if faults > 0 {
        let s = if faults == 1 { "" } else { "s" };
        return Some(Health::new(
            Level::Degraded,
            Cause::Dropouts,
            format!("{faults} dropout{s}"),
        ));
    }
    if let Some(w) = i.window {
        if w.min_dac_queue_ms
            .is_some_and(|ms| ms < i.thresholds.min_dac_queue_ms_warn)
        {
            return Some(Health::new(
                Level::Degraded,
                Cause::BufferLow,
                "Output buffer running low",
            ));
        }
        if w.sync_error_ms
            .is_some_and(|ms| ms.abs() > i.thresholds.sync_error_ms_warn)
        {
            return Some(Health::new(
                Level::Degraded,
                Cause::SyncErrorHigh,
                "Sync error high",
            ));
        }
    }
    Some(if i.muted {
        Health::new(Level::Degraded, Cause::Muted, "Muted")
    } else {
        Health::new(Level::Clean, Cause::Clean, "Audio clean")
    })
}

#[cfg(test)]
mod tests;
