use super::*;
use crate::engine::window::WindowTracker;
use crate::engine::window::tests::{base, formats, next};

fn figures(edit: impl FnOnce(&mut crate::model::Stats)) -> Figures {
    let a = base();
    let mut b = next(&a);
    edit(&mut b);
    let f = formats("ALAC", &a.session);
    let mut t = WindowTracker::default();
    t.push(a, &f);
    t.push(b, &f).unwrap()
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
