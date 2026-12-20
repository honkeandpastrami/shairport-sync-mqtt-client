//! Health verdict: this service's own rule on top of the player state.

use std::time::Duration;

use serde::Serialize;

use super::state::{PlayerState, is_clean_audio};
use super::window::Figures;
use crate::config;
use crate::model::{ClockStatus, DeviceState};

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
    ClockNotReady,
    DeviceBusy,
    Dropouts,
    BufferLow,
    SyncErrorHigh,
    Muted,
    DeviceNotPlaying,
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
    pub clock: Option<&'a ClockStatus>,
    pub device: Option<DeviceState>,
    pub muted: bool,
    /// The latest window of the current session, if any.
    pub window: Option<&'a Figures>,
    pub thresholds: &'a config::Health,
}

/// First match wins. `None` when there is no verdict to give (IDLE,
/// STOPPED, UNKNOWN).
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
        PlayerState::Idle | PlayerState::Stopped | PlayerState::Unknown => return None,
    }
    if i.clock.is_some_and(|c| !c.is_ok()) {
        return Some(Health::new(
            Level::Faulty,
            Cause::ClockNotReady,
            "AirPlay clock not ready",
        ));
    }
    if i.device == Some(DeviceState::Busy) {
        return Some(Health::new(
            Level::Faulty,
            Cause::DeviceBusy,
            "Output device busy",
        ));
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
        if w.avg_sync_error_ms
            .is_some_and(|ms| ms.abs() > i.thresholds.sync_error_ms_warn)
        {
            return Some(Health::new(
                Level::Degraded,
                Cause::SyncErrorHigh,
                "Sync error high",
            ));
        }
    }
    if is_clean_audio(i.state, i.clock, i.device, i.muted, faults) {
        return Some(Health::new(Level::Clean, Cause::Clean, "Audio clean"));
    }
    // Playing without faults, but not clean: the remaining clean-audio
    // conditions.
    Some(if i.muted {
        Health::new(Level::Degraded, Cause::Muted, "Muted")
    } else {
        Health::new(
            Level::Degraded,
            Cause::DeviceNotPlaying,
            "Output device not playing",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::window::WindowTracker;
    use crate::engine::window::tests::{base, formats, next};

    fn figures(edit: impl FnOnce(&mut crate::model::Stats)) -> Figures {
        let a = base();
        let mut b = next(&a);
        edit(&mut b);
        let f = formats("Classic", &a.session);
        let mut t = WindowTracker::default();
        t.push(a, &f);
        t.push(b, &f).unwrap()
    }

    struct Case {
        state: PlayerState,
        clock: Option<ClockStatus>,
        device: Option<DeviceState>,
        muted: bool,
        window: Option<Figures>,
    }

    impl Case {
        fn playing() -> Self {
            Self {
                state: PlayerState::Playing,
                clock: None,
                device: None,
                muted: false,
                window: Some(figures(|_| {})),
            }
        }

        fn eval(&self) -> Option<Health> {
            health(&HealthInputs {
                state: self.state,
                stats_silence: Duration::from_secs(9),
                clock: self.clock.as_ref(),
                device: self.device,
                muted: self.muted,
                window: self.window.as_ref(),
                thresholds: &config::Health::default(),
            })
        }
    }

    fn verdict(c: &Case) -> (Level, String) {
        let h = c.eval().expect("a verdict");
        (h.level, h.reason)
    }

    #[test]
    fn down_and_stalled_are_faulty() {
        let c = Case {
            state: PlayerState::Down,
            ..Case::playing()
        };
        assert_eq!(verdict(&c), (Level::Faulty, "Connection lost".into()));
        let c = Case {
            state: PlayerState::Stalled,
            ..Case::playing()
        };
        assert_eq!(verdict(&c), (Level::Faulty, "No statistics for 9 s".into()));
    }

    #[test]
    fn no_verdict_when_not_playing() {
        for state in [
            PlayerState::Idle,
            PlayerState::Stopped,
            PlayerState::Unknown,
        ] {
            assert_eq!(
                Case {
                    state,
                    ..Case::playing()
                }
                .eval(),
                None
            );
        }
    }

    #[test]
    fn clock_and_device() {
        let c = Case {
            clock: Some(ClockStatus("no_master".into())),
            ..Case::playing()
        };
        assert_eq!(
            verdict(&c),
            (Level::Faulty, "AirPlay clock not ready".into())
        );
        let c = Case {
            device: Some(DeviceState::Busy),
            ..Case::playing()
        };
        assert_eq!(verdict(&c), (Level::Faulty, "Output device busy".into()));
    }

    #[test]
    fn faulty_beats_degraded() {
        let c = Case {
            device: Some(DeviceState::Busy),
            window: Some(figures(|b| b.input.missing_packets = Some(10))),
            ..Case::playing()
        };
        assert_eq!(verdict(&c).0, Level::Faulty);
    }

    #[test]
    fn dropouts() {
        let c = Case {
            window: Some(figures(|b| b.output.output_breaks = Some(1))),
            ..Case::playing()
        };
        assert_eq!(verdict(&c), (Level::Degraded, "1 dropout".into()));
        let c = Case {
            window: Some(figures(|b| b.input.missing_packets = Some(4))),
            ..Case::playing()
        };
        assert_eq!(verdict(&c), (Level::Degraded, "2 dropouts".into()));
    }

    #[test]
    fn thresholds() {
        // 960 frames at 48 kHz = 20 ms: not below the 20 ms threshold.
        let c = Case {
            window: Some(figures(|b| b.output.dac_queue_frames = Some(960))),
            ..Case::playing()
        };
        assert_eq!(verdict(&c).0, Level::Clean);
        let c = Case {
            window: Some(figures(|b| b.output.dac_queue_frames = Some(959))),
            ..Case::playing()
        };
        assert_eq!(
            verdict(&c),
            (Level::Degraded, "Output buffer running low".into())
        );
        // -6 ms average: 250 samples * -288 frames.
        let c = Case {
            window: Some(figures(|b| {
                b.processing.sync_error_sum = Some(-2311 - 250 * 288)
            })),
            ..Case::playing()
        };
        assert_eq!(verdict(&c), (Level::Degraded, "Sync error high".into()));
    }

    #[test]
    fn clean() {
        assert_eq!(
            verdict(&Case::playing()),
            (Level::Clean, "Audio clean".into())
        );
        let c = Case {
            clock: Some(ClockStatus("ok".into())),
            device: Some(DeviceState::Playing),
            window: None,
            ..Case::playing()
        };
        assert_eq!(verdict(&c), (Level::Clean, "Audio clean".into()));
    }

    #[test]
    fn not_clean_without_faults() {
        let c = Case {
            muted: true,
            ..Case::playing()
        };
        assert_eq!(verdict(&c), (Level::Degraded, "Muted".into()));
        let c = Case {
            device: Some(DeviceState::Connected),
            ..Case::playing()
        };
        assert_eq!(
            verdict(&c),
            (Level::Degraded, "Output device not playing".into())
        );
    }
}
