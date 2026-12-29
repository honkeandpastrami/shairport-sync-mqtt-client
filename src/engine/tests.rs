//! Engine scenarios: sequences of messages and ticks on an injected clock.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bytes::Bytes;

use super::*;
use crate::model::fixtures;
use health::Level;

struct Harness {
    engine: Engine,
    t0: Instant,
    /// Seconds since t0.
    t: f64,
    events: Vec<Event>,
    /// Totals of the play session.
    missing: u64,
    underruns: u64,
}

impl Harness {
    fn new() -> Self {
        let settings = Settings::from(&Config::default());
        Self {
            engine: Engine::new(settings, vec![]),
            t0: Instant::now(),
            t: 0.0,
            events: vec![],
            missing: 0,
            underruns: 0,
        }
    }

    /// Connected, player online and idle.
    fn idle() -> Self {
        let mut h = Self::new();
        h.connect();
        h.online("0");
        h.events.clear();
        h
    }

    /// Playing for long enough to know the interval, with one point plotted.
    fn playing() -> Self {
        let mut h = Self::idle();
        h.play();
        for _ in 0..2 {
            h.stats();
        }
        h.events.clear();
        h
    }

    /// The player connects, in the order it publishes.
    fn online(&mut self, playing: &str) {
        self.live("playing", playing);
        self.live("status", "online");
    }

    /// The player's last will.
    fn offline(&mut self) {
        self.live("status", "offline");
    }

    /// A play session starts.
    fn play(&mut self) {
        (self.missing, self.underruns) = (0, 0);
        self.live("client_name", "Test iPhone");
        self.live("play_start", "--");
        self.live("ssnc/sdsc", "ALAC/44100/S16_LE/2");
        self.live("ssnc/odsc", "44100/S32_LE/2");
        self.live("stream_type", "Classic");
        self.live("playing", "1");
    }

    /// The next statistics, 2 s after the previous ones.
    fn stats(&mut self) {
        self.stats_with(2.0, 100);
    }

    fn stats_with(&mut self, secs: f64, dac_queue_ms: u64) {
        self.advance(secs);
        self.live("receiver_statistics", &format!("{}/0/0", self.missing));
        self.live(
            "player_statistics",
            &format!("1.00/11.3/{dac_queue_ms}.0/1600.0/{}/0", self.underruns),
        );
    }

    fn now(&self) -> Now {
        let d = Duration::from_secs_f64(self.t);
        Now {
            mono: self.t0 + d,
            wall: UNIX_EPOCH + Duration::from_secs(1_766_059_200) + d,
        }
    }

    fn input(&mut self, input: Input) {
        let now = self.now();
        let produced = self.engine.step(input, now);
        self.events.extend(produced);
    }

    fn advance(&mut self, secs: f64) {
        self.t += secs;
    }

    fn connect(&mut self) {
        self.input(Input::Link(LinkEvent::Connected));
    }

    fn publish(&mut self, sub: &str, payload: &[u8], retain: bool) {
        self.input(Input::Link(LinkEvent::Publish {
            topic: format!("shairport/{sub}"),
            payload: Bytes::copy_from_slice(payload),
            retain,
        }));
    }

    fn live(&mut self, sub: &str, payload: &str) {
        self.publish(sub, payload.as_bytes(), false);
    }

    fn retained(&mut self, sub: &str, payload: &str) {
        self.publish(sub, payload.as_bytes(), true);
    }

    /// Ticks once a second for `secs` seconds.
    fn ticks(&mut self, secs: u32) {
        for _ in 0..secs {
            self.advance(1.0);
            self.input(Input::Tick);
        }
    }

    fn state(&self) -> PlayerState {
        self.engine.snapshot(self.now()).state
    }

    fn snapshot(&self) -> Snapshot {
        self.engine.snapshot(self.now())
    }

    fn kinds(&self) -> Vec<Kind> {
        self.events.iter().map(|e| e.kind).collect()
    }

    /// Whether each point in the history has values: `false` is a gap.
    fn plotted(&self) -> Vec<bool> {
        self.snapshot()
            .history
            .iter()
            .map(|p| p.sync_error_ms.is_some())
            .collect()
    }

    fn verdict(&self) -> (Level, String) {
        let h = self.snapshot().health.expect("a verdict");
        (h.level, h.reason)
    }

    fn details(&self) -> Vec<&str> {
        self.events.iter().map(|e| e.detail.as_str()).collect()
    }
}

/// What the figures are is in the tests of `window`.
#[test]
fn statistics_reach_the_snapshot() {
    let mut h = Harness::playing();
    h.missing += 1;
    h.underruns += 1;
    h.stats();
    let s = h.snapshot();
    assert_eq!(s.state, PlayerState::Playing);
    let sm = s.smoothed.unwrap();
    assert!(sm.corrections_ppm.is_some_and(|v| (v - 11.3).abs() < 1e-9));
    assert_eq!(sm.min_dac_queue_ms, Some(100.0));
    assert_eq!(sm.min_buffer_ms, Some(1600.0));
    assert_eq!(s.figures.unwrap().faults.total(), 2);
    let point = s.history.last().unwrap();
    assert_eq!(point.sync_error_ms, Some(1.0));
    assert_eq!(point.min_dac_queue_ms, Some(100.0));
    let np = s.now_playing;
    assert_eq!(np.source_format.as_deref(), Some("ALAC 44.1 kHz"));
    assert_eq!(np.output_format.as_deref(), Some("S32_LE 44.1 kHz"));
    assert_eq!(np.stream_type, Some(StreamType::Classic));
}

// State

#[test]
fn unknown_until_connected_and_status_known() {
    let mut h = Harness::new();
    assert_eq!(h.state(), PlayerState::Unknown);
    h.connect();
    assert_eq!(h.state(), PlayerState::Unknown);
    h.live("status", "online");
    assert_eq!(h.state(), PlayerState::Idle);
}

#[test]
fn unknown_when_the_monitor_disconnects() {
    let mut h = Harness::playing();
    h.input(Input::Link(LinkEvent::Disconnected));
    assert_eq!(h.state(), PlayerState::Unknown);
    assert_eq!(h.kinds(), vec![Kind::MonitorDisconnected]);
    assert!(!h.snapshot().broker_connected);
}

/// The player doesn't tell a clean stop from a crash.
#[test]
fn an_offline_player_is_down() {
    let mut h = Harness::playing();
    h.offline();
    assert_eq!(h.state(), PlayerState::Down);
    assert_eq!(h.verdict(), (Level::Faulty, "Connection lost".into()));
    h.advance(31.0);
    h.online("0");
    assert_eq!(h.state(), PlayerState::Idle);
    assert_eq!(h.kinds(), [Kind::ConnectionLost, Kind::BackOnline]);
    assert_eq!(h.details(), ["", "Back after 31 s"]);
}

#[test]
fn a_player_that_lost_only_its_connection_is_still_playing() {
    let mut h = Harness::playing();
    h.offline();
    h.advance(5.0);
    h.online("1");
    assert_eq!(h.state(), PlayerState::Playing);
    assert_eq!(h.kinds(), [Kind::ConnectionLost, Kind::BackOnline]);
    h.stats();
    assert_eq!(h.verdict().0, Level::Clean);
}

#[test]
fn stalled_via_ticks_only() {
    let mut h = Harness::playing();
    h.stats();
    h.ticks(5);
    assert_eq!(h.state(), PlayerState::Playing);
    h.ticks(1);
    assert_eq!(h.state(), PlayerState::Stalled);
    assert_eq!(h.kinds(), [Kind::Stalled]);
    assert_eq!(h.details(), ["No statistics for 6 s"]);
    assert_eq!(h.verdict(), (Level::Faulty, "No statistics for 6 s".into()));
    h.ticks(3);
    assert_eq!(h.verdict().1, "No statistics for 9 s");
    h.stats();
    assert_eq!(h.state(), PlayerState::Playing);
    assert_eq!(h.kinds(), [Kind::Stalled, Kind::Recovered]);
}

#[test]
fn steady_statistics_never_stall() {
    let mut h = Harness::playing();
    for _ in 0..10 {
        h.stats();
        h.input(Input::Tick);
    }
    assert_eq!(h.state(), PlayerState::Playing);
    assert!(h.events.is_empty());
}

#[test]
fn the_measured_interval_sets_the_stall_time() {
    let mut h = Harness::idle();
    h.play();
    for _ in 0..4 {
        h.stats_with(5.0, 100);
    }
    h.ticks(14);
    assert_eq!(h.state(), PlayerState::Playing);
    h.ticks(1);
    assert_eq!(h.state(), PlayerState::Stalled);
}

/// It may be back with other settings, and send statistics less often, or none.
#[test]
fn the_interval_is_measured_again_when_a_player_connects() {
    let mut h = Harness::playing();
    h.stats();
    h.offline();
    h.online("0");
    h.play();
    h.ticks(600);
    assert_eq!(h.state(), PlayerState::Playing);
}

#[test]
fn pause_is_idle_and_resume_restarts_the_stall_clock() {
    let mut h = Harness::playing();
    h.stats();
    h.live("playing", "0");
    h.ticks(600);
    assert_eq!(h.state(), PlayerState::Idle);
    h.live("playing", "1");
    h.ticks(5);
    assert_eq!(h.state(), PlayerState::Playing);
    h.ticks(1);
    assert_eq!(h.state(), PlayerState::Stalled);
}

#[test]
fn stall_clock_restarts_on_reconnect() {
    let mut h = Harness::playing();
    h.stats();
    h.input(Input::Link(LinkEvent::Disconnected));
    h.ticks(30);
    h.connect();
    h.retained("status", "online");
    h.ticks(5);
    assert_eq!(h.state(), PlayerState::Playing);
    h.ticks(1);
    assert_eq!(h.state(), PlayerState::Stalled);
}

#[test]
fn retained_statistics_are_ignored() {
    let mut h = Harness::playing();
    h.stats();
    let before = h.snapshot().history.len();
    h.ticks(5);
    h.retained("receiver_statistics", "9/9/9");
    h.retained("player_statistics", fixtures::PLAYER_STATISTICS);
    assert_eq!(h.snapshot().history.len(), before);
    h.ticks(1);
    assert_eq!(h.state(), PlayerState::Stalled);
}

#[test]
fn the_state_when_this_service_starts_is_not_an_event() {
    for (status, playing, state) in [
        ("offline", "1", PlayerState::Down),
        ("online", "1", PlayerState::Playing),
        ("online", "0", PlayerState::Idle),
    ] {
        for status_first in [true, false] {
            let mut h = Harness::new();
            h.connect();
            if status_first {
                h.retained("status", status);
            }
            h.retained("playing", playing);
            if !status_first {
                h.retained("status", status);
            }
            assert_eq!(h.state(), state);
            assert!(h.events.is_empty(), "{:?}", h.kinds());
        }
    }
}

/// What it left says nothing about the player that comes back.
#[test]
fn retained_playing_of_an_offline_player_is_dropped() {
    let mut h = Harness::new();
    h.connect();
    h.retained("status", "offline");
    h.retained("playing", "1");
    h.live("status", "online");
    assert_eq!(h.state(), PlayerState::Idle);
}

/// Statistics the broker kept from before.
fn leftovers(h: &mut Harness) {
    h.retained("receiver_statistics", "7/0/0");
    h.retained("player_statistics", fixtures::PLAYER_STATISTICS);
}

#[test]
fn leftovers_change_nothing() {
    // This service starts while the player plays.
    let mut h = Harness::new();
    h.connect();
    leftovers(&mut h);
    h.retained("status", "online");
    h.retained("playing", "1");
    for _ in 0..4 {
        h.stats();
    }
    assert_eq!(h.verdict().0, Level::Clean);
    assert_eq!(h.snapshot().history_faults, 0);
    // The broker sends them again on every connection.
    h.input(Input::Link(LinkEvent::Disconnected));
    h.events.clear();
    h.connect();
    leftovers(&mut h);
    h.retained("status", "online");
    h.retained("playing", "1");
    h.stats();
    assert_eq!(h.verdict().0, Level::Clean);
    assert!(h.events.is_empty(), "{:?}", h.kinds());
}

// History

#[test]
fn idle_is_a_gap_in_the_history() {
    let mut h = Harness::playing();
    h.live("playing", "0");
    // The session's final statistics, after playing stopped.
    h.stats();
    h.ticks(60);
    h.live("playing", "1");
    h.stats();
    assert_eq!(h.plotted(), [true, false, true, false, true]);
}

#[test]
fn stall_is_a_gap_in_the_history() {
    let mut h = Harness::playing();
    h.stats();
    h.ticks(60);
    assert_eq!(h.state(), PlayerState::Stalled);
    h.stats();
    h.stats();
    assert_eq!(h.plotted(), [true, true, false, true, true]);
}

#[test]
fn offline_player_and_lost_broker_are_gaps_in_the_history() {
    let mut h = Harness::playing();
    h.offline();
    h.advance(1.0);
    h.online("1");
    h.stats();
    h.input(Input::Link(LinkEvent::Disconnected));
    h.advance(1.0);
    h.connect();
    h.stats();
    assert_eq!(h.plotted(), [true, false, true, false, true]);
}

// Playing events

#[test]
fn figures_are_dropped_when_older_than_the_history() {
    type End = fn(&mut Harness);
    let ends: [(&str, End); 3] = [
        ("player offline", Harness::offline),
        ("broker lost", |h| {
            h.input(Input::Link(LinkEvent::Disconnected));
        }),
        ("stopped", |h| h.live("playing", "0")),
    ];
    for (name, end) in ends {
        let mut h = Harness::playing();
        end(&mut h);
        h.ticks(600);
        let s = h.snapshot();
        assert!(s.figures.is_some() && s.smoothed.is_some(), "{name}");
        h.ticks(1);
        let s = h.snapshot();
        assert!(s.figures.is_none() && s.smoothed.is_none(), "{name}");
    }
}

#[test]
fn figures_are_back_with_new_statistics() {
    let mut h = Harness::playing();
    h.offline();
    h.ticks(601);
    h.online("0");
    h.play();
    assert!(h.snapshot().figures.is_none());
    h.stats();
    h.stats();
    assert!(h.snapshot().figures.is_some());
}

#[test]
fn started_and_stopped_playing() {
    let mut h = Harness::playing();
    h.live("playing", "0");
    h.live("playing", "1");
    h.live("playing", "1");
    assert_eq!(h.kinds(), [Kind::StoppedPlaying, Kind::StartedPlaying]);
    assert_eq!(h.details(), ["", "Test iPhone · ALAC 44.1 kHz"]);
    assert_eq!(h.events[1].title, "Started playing");
}

// Health and dropouts

#[test]
fn dropouts_coalesce_into_one_event() {
    let mut h = Harness::playing();
    h.missing += 1;
    h.underruns += 1;
    h.stats();
    assert_eq!(h.verdict(), (Level::Degraded, "2 dropouts".into()));
    h.stats();
    assert_eq!(h.verdict().0, Level::Clean, "2 s rule");
    h.missing += 1;
    h.stats();
    assert_eq!(h.kinds(), [Kind::Dropouts, Kind::Dropouts]);
    assert_eq!(h.events[0].id, h.events[1].id);
    assert_eq!(h.events[1].title, "3 dropouts");
    assert_eq!(h.events[1].detail, "Missing packets, Underruns");
    let s = h.snapshot();
    let kinds: Vec<_> = s.events.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [Kind::Dropouts, Kind::StartedPlaying]);
    assert_eq!(s.history_faults, 3);
}

#[test]
fn a_low_output_buffer_is_degraded() {
    let mut h = Harness::playing();
    h.stats_with(2.0, 10);
    assert_eq!(
        h.verdict(),
        (Level::Degraded, "Output buffer running low".into())
    );
}

#[test]
fn a_window_of_an_old_session_does_not_judge_the_new_one() {
    let mut h = Harness::playing();
    h.missing += 1;
    h.stats();
    assert_eq!(h.verdict().0, Level::Degraded);
    // A new session starts. Its first message is only a baseline.
    h.play();
    h.stats();
    assert_eq!(h.verdict().0, Level::Clean);
    assert!(
        h.snapshot().figures.is_some(),
        "last known figures are still shown"
    );
}

#[test]
fn muted_is_not_clean() {
    let mut h = Harness::playing();
    h.live("volume", "-144.00,0.00,0.00,0.00");
    assert_eq!(h.verdict().1, "Muted");
    h.live("volume", "");
    assert_eq!(h.verdict().0, Level::Clean);
}

// Snapshot

#[test]
fn snapshot_contents() {
    let mut h = Harness::playing();
    h.live("title", "A Song");
    h.live("artist", "An Artist");
    h.live("volume", "-20.00,-25.00,-96.00,0.00");
    h.live("cover", "\u{0}"); // not an image: dropped
    h.publish("cover", b"\x89PNG\r\n\x1a\nxxxx", false);
    h.stats();
    let s = h.snapshot();
    assert_eq!(s.player, "Shairport Sync");
    let np = &s.now_playing;
    assert_eq!(np.title.as_deref(), Some("A Song"));
    assert_eq!(np.client_name.as_deref(), Some("Test iPhone"));
    assert_eq!(np.stream_type, Some(StreamType::Classic));
    assert_eq!(np.volume, Some(-20.0));
    assert_eq!(np.cover_hash.as_ref().map(String::len), Some(16));
    assert!(s.last_seen.is_some() && s.last_stats.is_some());

    let json = serde_json::to_value(&s).unwrap();
    assert!(json["figures"].get("session").is_none(), "{json}");
}

#[test]
fn retained_messages_do_not_update_last_seen() {
    let mut h = Harness::new();
    h.connect();
    h.retained("status", "offline");
    h.retained("title", "Old");
    assert_eq!(h.snapshot().last_seen, None);
    h.live("status", "online");
    assert!(h.snapshot().last_seen.is_some());
}

#[test]
fn malformed_and_unknown_messages_are_dropped() {
    let mut h = Harness::idle();
    h.live("player_statistics", "1/2/3");
    h.live("status", "sleeping");
    h.live("remote", "play");
    h.live("unknown_topic", "x");
    assert_eq!(h.state(), PlayerState::Idle);
    assert!(h.events.is_empty());
}

#[test]
fn loaded_events_are_shown_newest_first() {
    let loaded: Vec<Event> = (0..10)
        .map(|id| Event {
            id,
            ts: id as i64,
            kind: Kind::StartedPlaying,
            severity: events::Severity::Ok,
            title: format!("e{id}"),
            detail: String::new(),
        })
        .collect();
    let e = Engine::new(Settings::from(&Config::default()), loaded);
    let now = Now {
        mono: Instant::now(),
        wall: SystemTime::now(),
    };
    let titles: Vec<_> = e
        .snapshot(now)
        .events
        .into_iter()
        .map(|e| e.title)
        .collect();
    assert_eq!(titles, vec!["e9", "e8", "e7", "e6", "e5", "e4", "e3", "e2"]);
}

#[test]
fn duration_text_rounds_down() {
    assert_eq!(duration_text(Duration::from_secs(31)), "31 s");
    assert_eq!(duration_text(Duration::from_secs(250)), "4 min");
    assert_eq!(duration_text(Duration::from_secs(7500)), "2 h 5 min");
}
