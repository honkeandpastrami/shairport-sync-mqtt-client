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
mod tests {
    use super::*;

    fn inputs() -> StateInputs {
        StateInputs {
            connected: true,
            status: Some(Status::Online),
            playing: false,
            stats_interval: 2.0,
            stats_silence: Duration::ZERO,
        }
    }

    #[test]
    fn unknown_when_disconnected_or_no_status() {
        let i = StateInputs {
            connected: false,
            ..inputs()
        };
        assert_eq!(evaluate(&i), PlayerState::Unknown);
        let i = StateInputs {
            status: None,
            ..inputs()
        };
        assert_eq!(evaluate(&i), PlayerState::Unknown);
        // Disconnected wins even over a known status.
        let i = StateInputs {
            connected: false,
            status: Some(Status::Lost),
            ..inputs()
        };
        assert_eq!(evaluate(&i), PlayerState::Unknown);
    }

    #[test]
    fn down_and_stopped_ignore_playing() {
        let i = StateInputs {
            status: Some(Status::Lost),
            playing: true,
            ..inputs()
        };
        assert_eq!(evaluate(&i), PlayerState::Down);
        let i = StateInputs {
            status: Some(Status::Offline),
            playing: true,
            ..inputs()
        };
        assert_eq!(evaluate(&i), PlayerState::Stopped);
    }

    #[test]
    fn stalled_after_three_intervals() {
        let at = |secs: f64| StateInputs {
            playing: true,
            stats_silence: Duration::from_secs_f64(secs),
            ..inputs()
        };
        assert_eq!(evaluate(&at(5.9)), PlayerState::Playing);
        assert_eq!(evaluate(&at(6.0)), PlayerState::Stalled);
    }

    #[test]
    fn never_stalled_when_statistics_are_off() {
        let i = StateInputs {
            playing: true,
            stats_interval: 0.0,
            stats_silence: Duration::from_secs(3600),
            ..inputs()
        };
        assert_eq!(evaluate(&i), PlayerState::Playing);
    }

    #[test]
    fn idle_is_never_stalled() {
        let i = StateInputs {
            stats_silence: Duration::from_secs(3600),
            ..inputs()
        };
        assert_eq!(evaluate(&i), PlayerState::Idle);
    }

    #[test]
    fn clean_audio_rule() {
        let ok = ClockStatus("ok".into());
        let bad = ClockStatus("not_ready".into());
        let p = PlayerState::Playing;
        assert!(is_clean_audio(p, None, None, false, 0));
        assert!(is_clean_audio(
            p,
            Some(&ok),
            Some(DeviceState::Playing),
            false,
            0
        ));
        assert!(!is_clean_audio(PlayerState::Idle, None, None, false, 0));
        assert!(!is_clean_audio(p, Some(&bad), None, false, 0));
        assert!(!is_clean_audio(
            p,
            None,
            Some(DeviceState::Connected),
            false,
            0
        ));
        assert!(!is_clean_audio(p, None, None, true, 0));
        assert!(!is_clean_audio(p, None, None, false, 1));
    }
}
