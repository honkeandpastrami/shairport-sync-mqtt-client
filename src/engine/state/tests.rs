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
