use super::*;
use crate::engine::health::{Cause, Health, Level};

fn snap(connected: bool, state: PlayerState, level: Option<Level>) -> Snapshot {
    let mut s = crate::web::view::tests::playing();
    s.broker_connected = connected;
    s.state = state;
    s.health = level.map(|level| Health {
        level,
        cause: Cause::Clean,
        reason: String::new(),
    });
    s
}

#[test]
fn publishes_everything_on_connect_then_only_changes() {
    let mut r = Republisher::new("m");
    assert_eq!(
        r.next(&snap(true, PlayerState::Playing, Some(Level::Clean))),
        [
            ("m/state", "playing"),
            ("m/health", "clean"),
            ("m/playing", "1")
        ]
    );
    assert!(
        r.next(&snap(true, PlayerState::Playing, Some(Level::Clean)))
            .is_empty()
    );
    assert_eq!(
        r.next(&snap(true, PlayerState::Playing, Some(Level::Degraded))),
        [("m/health", "degraded")]
    );
    assert_eq!(
        r.next(&snap(true, PlayerState::Stalled, Some(Level::Faulty))),
        [
            ("m/state", "stalled"),
            ("m/health", "faulty"),
            ("m/playing", "0")
        ]
    );
    assert_eq!(
        r.next(&snap(true, PlayerState::Idle, None)),
        [("m/state", "idle"), ("m/health", "none")]
    );
}

#[test]
fn republishes_everything_after_a_reconnect() {
    let mut r = Republisher::new("m");
    r.next(&snap(true, PlayerState::Idle, None));
    assert!(r.next(&snap(false, PlayerState::Unknown, None)).is_empty());
    assert_eq!(r.farewell(), None);
    assert_eq!(
        r.next(&snap(true, PlayerState::Idle, None)),
        [
            ("m/state", "idle"),
            ("m/health", "none"),
            ("m/playing", "0")
        ]
    );
    assert_eq!(r.farewell(), Some(("m/state", "unknown")));
}

#[test]
fn every_state_maps_to_the_contract() {
    let mut r = Republisher::new("m");
    for (state, text, playing) in [
        (PlayerState::Unknown, "unknown", "0"),
        (PlayerState::Down, "down", "0"),
        (PlayerState::Stopped, "stopped", "0"),
        (PlayerState::Stalled, "stalled", "0"),
        (PlayerState::Playing, "playing", "1"),
        (PlayerState::Idle, "idle", "0"),
    ] {
        r.published = None;
        let out = r.next(&snap(true, state, None));
        assert_eq!(out[0], ("m/state", text));
        assert_eq!(out[2], ("m/playing", playing));
    }
}
