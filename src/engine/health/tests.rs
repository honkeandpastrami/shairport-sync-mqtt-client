use super::*;
use crate::engine::window::Faults;

fn figures(edit: impl FnOnce(&mut Figures)) -> Figures {
    let mut f = Figures {
        session: 1,
        window_secs: 2.0,
        sync_error_ms: Some(0.1),
        corrections_ppm: Some(10.0),
        input_kbit_s: Some(256.0),
        min_dac_queue_ms: Some(100.0),
        min_buffer_ms: Some(1600.0),
        faults: Faults::default(),
    };
    edit(&mut f);
    f
}

struct Case {
    state: PlayerState,
    muted: bool,
    window: Option<Figures>,
}

impl Case {
    fn playing() -> Self {
        Self {
            state: PlayerState::Playing,
            muted: false,
            window: Some(figures(|_| {})),
        }
    }

    fn eval(&self) -> Option<Health> {
        health(&HealthInputs {
            state: self.state,
            stats_silence: Duration::from_secs(9),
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
    for state in [PlayerState::Idle, PlayerState::Unknown] {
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
fn dropouts() {
    let c = Case {
        window: Some(figures(|f| f.faults.underruns = Some(1))),
        ..Case::playing()
    };
    assert_eq!(verdict(&c), (Level::Degraded, "1 dropout".into()));
    let c = Case {
        window: Some(figures(|f| f.faults.missing_packets = Some(2))),
        ..Case::playing()
    };
    assert_eq!(verdict(&c), (Level::Degraded, "2 dropouts".into()));
}

#[test]
fn thresholds() {
    // At the threshold is not below it.
    let c = Case {
        window: Some(figures(|f| f.min_dac_queue_ms = Some(20.0))),
        ..Case::playing()
    };
    assert_eq!(verdict(&c).0, Level::Clean);
    let c = Case {
        window: Some(figures(|f| f.min_dac_queue_ms = Some(19.9))),
        ..Case::playing()
    };
    assert_eq!(
        verdict(&c),
        (Level::Degraded, "Output buffer running low".into())
    );
    let c = Case {
        window: Some(figures(|f| f.sync_error_ms = Some(-6.0))),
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
        window: None,
        ..Case::playing()
    };
    assert_eq!(verdict(&c), (Level::Clean, "Audio clean".into()));
}

#[test]
fn muted_is_not_clean() {
    let c = Case {
        muted: true,
        ..Case::playing()
    };
    assert_eq!(verdict(&c), (Level::Degraded, "Muted".into()));
}
