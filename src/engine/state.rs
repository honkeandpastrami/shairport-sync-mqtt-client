//! Player state (MQTT-RECEIVER.md §5.2).

use std::time::Duration;

use serde::Serialize;

use crate::model::Status;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayerState {
    Unknown,
    Down,
    Stalled,
    Playing,
    Idle,
}

impl PlayerState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Down => "down",
            Self::Stalled => "stalled",
            Self::Playing => "playing",
            Self::Idle => "idle",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct StateInputs {
    /// This service's broker connection.
    pub connected: bool,
    pub status: Option<Status>,
    pub playing: bool,
    /// Seconds. `None` when not known, or statistics are off.
    pub stats_interval: Option<f64>,
    /// Time since the latest statistics arrived, or since it was last
    /// reasonable to expect some (playback started, broker connected).
    pub stats_silence: Duration,
}

/// First match wins.
pub fn evaluate(i: &StateInputs) -> PlayerState {
    match i.status {
        _ if !i.connected => PlayerState::Unknown,
        None => PlayerState::Unknown,
        Some(Status::Offline) => PlayerState::Down,
        Some(Status::Online) if i.playing && is_stalled(i) => PlayerState::Stalled,
        Some(Status::Online) if i.playing => PlayerState::Playing,
        Some(Status::Online) => PlayerState::Idle,
    }
}

fn is_stalled(i: &StateInputs) -> bool {
    i.stats_interval
        .is_some_and(|secs| i.stats_silence.as_secs_f64() >= 3.0 * secs)
}

#[cfg(test)]
mod tests;
