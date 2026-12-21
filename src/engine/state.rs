//! Player state (MQTT-RECEIVER.md §5.2).

use std::time::Duration;

use serde::Serialize;

use crate::model::{ClockStatus, DeviceState, Status};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayerState {
    Unknown,
    Down,
    Stopped,
    Stalled,
    Playing,
    Idle,
}

impl PlayerState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Down => "down",
            Self::Stopped => "stopped",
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
    /// Seconds; 0 means statistics are off.
    pub stats_interval: f64,
    /// Time since the latest `stats` arrived, or since it was last
    /// reasonable to expect one (playback started, broker connected).
    pub stats_silence: Duration,
}

/// First match wins.
pub fn evaluate(i: &StateInputs) -> PlayerState {
    match i.status {
        _ if !i.connected => PlayerState::Unknown,
        None => PlayerState::Unknown,
        Some(Status::Lost) => PlayerState::Down,
        Some(Status::Offline) => PlayerState::Stopped,
        Some(Status::Online) if i.playing && is_stalled(i) => PlayerState::Stalled,
        Some(Status::Online) if i.playing => PlayerState::Playing,
        Some(Status::Online) => PlayerState::Idle,
    }
}

fn is_stalled(i: &StateInputs) -> bool {
    i.stats_interval > 0.0 && i.stats_silence.as_secs_f64() >= 3.0 * i.stats_interval
}

/// Clean audio over a window (§5.2): playing, clock `ok` when published,
/// device `playing` when published, not muted, no audible faults.
pub fn is_clean_audio(
    state: PlayerState,
    clock: Option<&ClockStatus>,
    device: Option<DeviceState>,
    muted: bool,
    audible_faults: u64,
) -> bool {
    state == PlayerState::Playing
        && clock.is_none_or(ClockStatus::is_ok)
        && device.is_none_or(|d| d == DeviceState::Playing)
        && !muted
        && audible_faults == 0
}

#[cfg(test)]
mod tests;
