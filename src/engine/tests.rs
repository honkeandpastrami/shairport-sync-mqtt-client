//! Engine scenarios: sequences of messages and ticks on an injected clock.
//! Every scenario that a player takes part in runs with both players, and must
//! give the same result.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bytes::Bytes;

use super::*;
use crate::model::fixtures;
use health::Level;

const SESSION: &str = "9f1c2a7be04d5531";

/// The two builds of Shairport Sync (docs/player-topics.md).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Player {
    /// Publishes raw counters in `stats`.
    Counters,
    /// Publishes ready-made figures in `player_statistics`.
    Figures,
}

const BOTH: [Player; 2] = [Player::Counters, Player::Figures];

struct Harness {
    engine: Engine,
    player: Player,
    t0: Instant,
    /// Seconds since t0.
    t: f64,
    events: Vec<Event>,
    seq: u64,
    /// Totals of the play session.
    missing: u64,
    underruns: u64,
}

impl Harness {
    fn new(player: Player) -> Self {
        let settings = Settings::from(&Config::default());
        Self {
            engine: Engine::new(settings, vec![]),
            player,
            t0: Instant::now(),
            t: 0.0,
            events: vec![],
            seq: 1000,
            missing: 0,
            underruns: 0,
        }
    }

    /// Connected, player online and idle.
    fn idle(player: Player) -> Self {
        let mut h = Self::new(player);
        h.connect();
        h.online("0");
        h.events.clear();
        h
    }

    /// Playing for long enough to know the interval, with one point plotted.
    fn playing(player: Player) -> Self {
        let mut h = Self::idle(player);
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
        if self.player == Player::Counters {
            self.live("instance", r#"{"v":1}"#);
        }
    }

    /// The player's own last will. The first one also has a clean stop.
    fn offline(&mut self) {
        let payload = match self.player {
            Player::Counters => "lost",
            Player::Figures => "offline",
        };
        self.live("status", payload);
    }

    /// A play session starts.
    fn play(&mut self) {
        (self.missing, self.underruns) = (0, 0);
        self.live("client_name", "Test iPhone");
        self.live("play_start", "--");
        match self.player {
            Player::Counters => {
                self.live("session_source", fixtures::SESSION_SOURCE_CLASSIC);
                self.live("session_output", fixtures::SESSION_OUTPUT);
            }
            Player::Figures => {
                self.live("ssnc/sdsc", "ALAC/44100/S16_LE/2");
                self.live("ssnc/odsc", "44100/S32_LE/2");
            }
        }
        self.live("stream_type", "Classic");
        self.live("playing", "1");
    }

    /// The next statistics, 2 s after the previous ones.
    fn stats(&mut self) {
        self.stats_with(2.0, 100, 200);
    }

    fn stats_with(&mut self, secs: f64, dac_queue_ms: u64, buffer_packets: i64) {
        self.advance(secs);
        match self.player {
            Player::Counters => {
                let mut s = Stats::parse(fixtures::STATS.as_bytes()).unwrap();
                let n = self.seq - 1000;
                s.seq = self.seq;
                s.t_us += n * 2_000_000;
                let p = &mut s.processing;
                p.sync_samples = p.sync_samples.map(|x| x + n * 250);
                p.sync_error_sum = p.sync_error_sum.map(|x| x + n as i64 * 11_025);
                p.frames_inserted = p.frames_inserted.map(|x| x + n);
                s.output.frames_sent = s.output.frames_sent.map(|x| x + n * 88_200);
                s.output.output_breaks = Some(self.underruns);
                s.output.dac_queue_frames = Some(dac_queue_ms * 441 / 10);
                s.input.missing_packets = Some(self.missing);
                s.input.buffer_packets = Some(buffer_packets);
                self.live("stats", &stats_json(&s));
            }
            Player::Figures => {
                let buffer_ms = buffer_packets as f64 * 352.0 / 44.1;
                self.live("receiver_statistics", &format!("{}/0/0", self.missing));
                self.live(
                    "player_statistics",
                    &format!(
                        "1.00/11.3/{dac_queue_ms}.0/{buffer_ms:.1}/{}/0",
                        self.underruns
                    ),
                );
            }
        }
        self.seq += 1;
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

fn stats_json(s: &Stats) -> String {
    let (i, p, o) = (&s.input, &s.processing, &s.output);
    serde_json::json!({
        "v": 1, "session": s.session, "seq": s.seq, "t_us": s.t_us,
        "input": {
            "rx_bytes": i.rx_bytes,
            "missing_packets": i.missing_packets,
            "buffer_packets": i.buffer_packets,
        },
        "processing": {
            "sync_samples": p.sync_samples,
            "sync_error_sum": p.sync_error_sum,
            "frames_inserted": p.frames_inserted,
            "frames_deleted": p.frames_deleted,
            "resyncs": p.resyncs,
            "late_frame_drops": p.late_frame_drops,
        },
        "output": {
            "frames_sent": o.frames_sent,
            "output_breaks": o.output_breaks,
            "dac_queue_frames": o.dac_queue_frames,
        },
    })
    .to_string()
}

// The same page with both players

/// The figures, as rounded on the page. What they are is in the tests of
/// `window` and `summary`.
#[test]
fn both_players_show_the_same() {
    let [a, b] = BOTH.map(|player| {
        let mut h = Harness::playing(player);
        h.missing += 1;
        h.underruns += 1;
        h.stats();
        h.stats();
        let s = h.snapshot();
        let sm = s.smoothed.unwrap();
        let point = s.history.last().unwrap();
        let r = |v: Option<f64>| v.map(|v| (v * 10.0).round() / 10.0);
        let figures = [
            r(sm.corrections_ppm),
            r(sm.min_dac_queue_ms),
            r(sm.min_buffer_ms),
            r(point.sync_error_ms),
            r(point.min_dac_queue_ms),
        ];
        let np = s.now_playing;
        (
            (s.state, s.health, figures, s.figures.unwrap().faults),
            (np.source_format, np.output_format, np.stream_type),
            (np.client_name, s.history.len(), s.history_faults),
            s.events,
        )
    });
    assert_eq!(a, b);
    assert_eq!(a.0.0, PlayerState::Playing);
    assert!(a.0.2.iter().all(Option::is_some), "{:?}", a.0.2);
    assert_eq!(a.1.0.as_deref(), Some("ALAC 44.1 kHz"));
    assert_eq!(a.1.1.as_deref(), Some("S32_LE 44.1 kHz"));
}

// State

#[test]
fn unknown_until_connected_and_status_known() {
    let mut h = Harness::new(Player::Figures);
    assert_eq!(h.state(), PlayerState::Unknown);
    h.connect();
    assert_eq!(h.state(), PlayerState::Unknown);
    h.live("status", "online");
    assert_eq!(h.state(), PlayerState::Idle);
}

#[test]
fn unknown_when_the_monitor_disconnects() {
    let mut h = Harness::playing(Player::Figures);
    h.input(Input::Link(LinkEvent::Disconnected));
    assert_eq!(h.state(), PlayerState::Unknown);
    assert_eq!(h.kinds(), vec![Kind::MonitorDisconnected]);
    assert!(!h.snapshot().broker_connected);
}

/// A clean stop looks the same as a crash, because one of the players can't
/// tell them apart.
#[test]
fn any_offline_player_is_down() {
    for player in BOTH {
        for payload in ["offline", "lost"] {
            let mut h = Harness::playing(player);
            h.live("status", payload);
            assert_eq!(h.state(), PlayerState::Down);
            assert_eq!(h.verdict(), (Level::Faulty, "Connection lost".into()));
            h.advance(31.0);
            h.online("0");
            assert_eq!(h.state(), PlayerState::Idle);
            assert_eq!(h.kinds(), [Kind::ConnectionLost, Kind::BackOnline]);
            assert_eq!(
                h.details(),
                [
                    "Stopped, crashed or cut off, while playing",
                    "Back after 31 s"
                ]
            );
        }
    }
}

#[test]
fn a_player_that_lost_only_its_connection_is_still_playing() {
    for player in BOTH {
        let mut h = Harness::playing(player);
        h.offline();
        h.advance(5.0);
        h.online("1");
        assert_eq!(h.state(), PlayerState::Playing);
        assert_eq!(h.kinds(), [Kind::ConnectionLost, Kind::BackOnline]);
        h.stats();
        assert_eq!(h.verdict().0, Level::Clean);
    }
}

#[test]
fn stalled_via_ticks_only() {
    for player in BOTH {
        let mut h = Harness::playing(player);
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
}

#[test]
fn steady_statistics_never_stall() {
    for player in BOTH {
        let mut h = Harness::playing(player);
        for _ in 0..10 {
            h.stats();
            h.input(Input::Tick);
        }
        assert_eq!(h.state(), PlayerState::Playing);
        assert!(h.events.is_empty());
    }
}

#[test]
fn the_measured_interval_sets_the_stall_time() {
    for player in BOTH {
        let mut h = Harness::idle(player);
        h.play();
        for _ in 0..4 {
            h.stats_with(5.0, 100, 200);
        }
        h.ticks(14);
        assert_eq!(h.state(), PlayerState::Playing);
        h.ticks(1);
        assert_eq!(h.state(), PlayerState::Stalled);
    }
}

/// The next player may send statistics less often, or none.
#[test]
fn the_interval_is_measured_again_when_a_player_connects() {
    for player in BOTH {
        let mut h = Harness::playing(player);
        h.stats();
        h.offline();
        h.online("0");
        h.play();
        h.ticks(600);
        assert_eq!(h.state(), PlayerState::Playing);
    }
}

#[test]
fn pause_is_idle_and_resume_restarts_the_stall_clock() {
    for player in BOTH {
        let mut h = Harness::playing(player);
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
}

#[test]
fn stall_clock_restarts_on_reconnect() {
    for player in BOTH {
        let mut h = Harness::playing(player);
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
}

/// Retained, they can also be from a player that is gone.
#[test]
fn retained_statistics_are_ignored() {
    for player in BOTH {
        let mut h = Harness::playing(player);
        h.stats();
        let before = h.snapshot().history.len();
        h.ticks(5);
        h.retained("stats", fixtures::STATS);
        h.retained("receiver_statistics", "9/9/9");
        h.retained("player_statistics", fixtures::PLAYER_STATISTICS);
        assert_eq!(h.snapshot().history.len(), before);
        h.ticks(1);
        assert_eq!(h.state(), PlayerState::Stalled);
    }
}

#[test]
fn the_state_when_this_service_starts_is_not_an_event() {
    for (status, playing, state) in [
        ("lost", "1", PlayerState::Down),
        ("offline", "1", PlayerState::Down),
        ("online", "1", PlayerState::Playing),
        ("online", "0", PlayerState::Idle),
    ] {
        for status_first in [true, false] {
            let mut h = Harness::new(Player::Counters);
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
    let mut h = Harness::new(Player::Counters);
    h.connect();
    h.retained("status", "lost");
    h.retained("playing", "1");
    h.live("status", "online");
    assert_eq!(h.state(), PlayerState::Idle);
}

// Swapping the players

/// Everything both players can leave on the broker.
fn leftovers(h: &mut Harness) {
    h.retained("instance", r#"{"v":1}"#);
    h.retained("session_source", fixtures::SESSION_SOURCE_CLASSIC);
    h.retained("session_output", fixtures::SESSION_OUTPUT);
    h.retained("clock_status", "not_ready");
    h.retained("device_state", "busy");
    h.retained("stats", fixtures::STATS);
    h.retained("receiver_statistics", "7/0/0");
    h.retained("player_statistics", fixtures::PLAYER_STATISTICS);
}

#[test]
fn swapping_players_while_this_service_runs() {
    for (first, second) in [
        (Player::Counters, Player::Figures),
        (Player::Figures, Player::Counters),
    ] {
        let mut h = Harness::playing(first);
        h.live("playing", "0");
        h.offline();
        h.player = second;
        h.events.clear();
        h.advance(4.0);
        h.online("0");
        h.play();
        for _ in 0..4 {
            h.stats();
        }
        let s = h.snapshot();
        assert_eq!(h.verdict(), (Level::Clean, "Audio clean".into()));
        assert_eq!(h.kinds(), [Kind::BackOnline, Kind::StartedPlaying]);
        assert_eq!(s.history.last().unwrap().min_dac_queue_ms, Some(100.0));
        assert_eq!(h.plotted(), [true, false, true, true, true]);
        h.ticks(6);
        assert_eq!(h.state(), PlayerState::Stalled);
    }
}

#[test]
fn leftovers_change_nothing() {
    for player in BOTH {
        // This service starts while the player plays.
        let mut h = Harness::new(player);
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
}

/// A player may not publish its formats. Those of the other don't apply then.
#[test]
fn formats_follow_the_player_that_sends_statistics() {
    let mut h = Harness::playing(Player::Counters);
    assert!(h.snapshot().now_playing.output_format.is_some());
    h.player = Player::Figures;
    h.stats();
    let np = h.snapshot().now_playing;
    assert_eq!((np.source_format, np.output_format), (None, None));

    let mut h = Harness::playing(Player::Figures);
    h.player = Player::Counters;
    h.live("session_source", "s2/Buffered/AAC/48000/F24/2");
    h.live("session_output", "s2/48000/S16_LE/2");
    let np = h.snapshot().now_playing;
    assert_eq!(np.source_format.as_deref(), Some("AAC 48 kHz"));
    assert_eq!(np.output_format.as_deref(), Some("S16_LE 48 kHz"));
}

// History

#[test]
fn idle_is_a_gap_in_the_history() {
    for player in BOTH {
        let mut h = Harness::playing(player);
        h.live("playing", "0");
        // The session's final statistics, after playing stopped.
        h.stats();
        h.ticks(60);
        h.live("playing", "1");
        h.stats();
        assert_eq!(h.plotted(), [true, false, true, false, true]);
    }
}

#[test]
fn stall_is_a_gap_in_the_history() {
    for player in BOTH {
        let mut h = Harness::playing(player);
        h.stats();
        h.ticks(60);
        assert_eq!(h.state(), PlayerState::Stalled);
        h.stats();
        h.stats();
        assert_eq!(h.plotted(), [true, true, false, true, true]);
    }
}

#[test]
fn offline_player_and_lost_broker_are_gaps_in_the_history() {
    for player in BOTH {
        let mut h = Harness::playing(player);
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
}

// Playing events

#[test]
fn started_and_stopped_playing() {
    for player in BOTH {
        let mut h = Harness::playing(player);
        h.live("playing", "0");
        h.live("playing", "1");
        h.live("playing", "1");
        assert_eq!(h.kinds(), [Kind::StoppedPlaying, Kind::StartedPlaying]);
        assert_eq!(h.details(), ["", "Test iPhone · ALAC 44.1 kHz"]);
        assert_eq!(h.events[1].title, "Started playing");
    }
}

// Health and dropouts

#[test]
fn stats_are_skipped_until_formats_are_known() {
    let mut h = Harness::idle(Player::Counters);
    h.live("playing", "1");
    h.stats();
    h.stats();
    assert!(h.snapshot().figures.is_none());
    h.live("session_source", fixtures::SESSION_SOURCE_CLASSIC);
    h.live("session_output", fixtures::SESSION_OUTPUT);
    h.stats();
    assert!(
        h.snapshot().figures.is_none(),
        "first known message is the baseline"
    );
    h.stats();
    assert!(h.snapshot().figures.is_some());
}

#[test]
fn dropouts_coalesce_into_one_event() {
    for player in BOTH {
        let mut h = Harness::playing(player);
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
}

#[test]
fn a_low_output_buffer_is_judged_alike() {
    for player in BOTH {
        let mut h = Harness::playing(player);
        h.stats_with(2.0, 10, 200);
        assert_eq!(
            h.verdict(),
            (Level::Degraded, "Output buffer running low".into())
        );
    }
}

#[test]
fn a_window_of_an_old_session_does_not_judge_the_new_one() {
    for player in BOTH {
        let mut h = Harness::playing(player);
        h.missing += 1;
        h.stats();
        assert_eq!(h.verdict().0, Level::Degraded);
        // A new session starts. Its first message is only a baseline.
        match player {
            Player::Counters => {
                let mut s = Stats::parse(fixtures::STATS.as_bytes()).unwrap();
                s.session = "0123456789abcdef".into();
                h.live("stats", &stats_json(&s));
            }
            Player::Figures => {
                h.play();
                h.stats();
            }
        }
        assert_eq!(h.verdict().0, Level::Clean);
        assert!(
            h.snapshot().figures.is_some(),
            "last known figures are still shown"
        );
    }
}

#[test]
fn muted_is_not_clean() {
    let mut h = Harness::playing(Player::Figures);
    h.live("volume", "-144.00,0.00,0.00,0.00");
    assert_eq!(h.verdict().1, "Muted");
    h.live("volume", "");
    assert_eq!(h.verdict().0, Level::Clean);
}

// Snapshot

#[test]
fn snapshot_contents() {
    let mut h = Harness::playing(Player::Counters);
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

    let json = serde_json::to_string(&s).unwrap();
    assert!(!json.contains(SESSION), "session id leaked: {json}");
}

#[test]
fn retained_messages_do_not_update_last_seen() {
    let mut h = Harness::new(Player::Figures);
    h.connect();
    h.retained("status", "lost");
    h.retained("title", "Old");
    assert_eq!(h.snapshot().last_seen, None);
    h.live("status", "online");
    assert!(h.snapshot().last_seen.is_some());
}

#[test]
fn malformed_and_unknown_messages_are_dropped() {
    let mut h = Harness::idle(Player::Figures);
    h.live("stats", r#"{"v":2,"session":"x"}"#);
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
