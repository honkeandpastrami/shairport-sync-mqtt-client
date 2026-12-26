//! Engine scenarios: sequences of messages and ticks on an injected clock.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bytes::Bytes;

use super::*;
use crate::model::fixtures;

const SESSION: &str = "9f1c2a7be04d5531";
const INSTANCE_A: &str = "9f1c2a7be04d5531";
const INSTANCE_B: &str = "0d1e2f3a4b5c6d7e";

struct Harness {
    engine: Engine,
    t0: Instant,
    /// Seconds since t0.
    t: f64,
    events: Vec<Event>,
    seq: u64,
}

impl Harness {
    fn new() -> Self {
        let settings = Settings::from(&Config::default());
        Self {
            engine: Engine::new(settings, vec![]),
            t0: Instant::now(),
            t: 0.0,
            events: vec![],
            seq: 1000,
        }
    }

    /// Connected, player online with instance A, idle, session formats known.
    fn idle() -> Self {
        let mut h = Self::new();
        h.connect();
        h.live("status", "online");
        h.live("instance", &instance(INSTANCE_A));
        h.live("playing", "0");
        h.live("session_source", fixtures::SESSION_SOURCE_CLASSIC);
        h.live("session_output", fixtures::SESSION_OUTPUT);
        h.events.clear();
        h
    }

    /// Playing, with one stats message as the baseline.
    fn playing() -> Self {
        let mut h = Self::idle();
        h.live("client_name", "Test iPhone");
        h.live("playing", "1");
        h.stats(|_| {});
        h.events.clear();
        h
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

    /// Publishes the next stats message of SESSION, 2 s of audio after the
    /// previous one, after advancing the clock 2 s.
    fn stats(&mut self, edit: impl FnOnce(&mut Stats)) {
        let mut s = Stats::parse(fixtures::STATS.as_bytes()).unwrap();
        let n = self.seq - 1000;
        s.seq = self.seq;
        s.t_us += n * 2_000_000;
        let p = &mut s.processing;
        p.sync_samples = p.sync_samples.map(|x| x + n * 250);
        p.sync_error_sum = p.sync_error_sum.map(|x| x + n as i64 * 100);
        let o = &mut s.output;
        o.frames_sent = o.frames_sent.map(|x| x + n * 88_200);
        o.dac_frames = o.dac_frames.map(|x| x + n * 88_200);
        o.dac_raw_us = o.dac_raw_us.map(|x| x + n * 2_000_000);
        o.dac_corrected_us = o.dac_corrected_us.map(|x| x + n * 2_000_000);
        s.input.rx_frames = s.input.rx_frames.map(|x| x + n * 88_200);
        edit(&mut s);
        self.seq += 1;
        self.advance(2.0);
        let json = stats_json(&s);
        self.live("stats", &json);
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
}

fn instance(id: &str) -> String {
    fixtures::INSTANCE.replace(INSTANCE_A, id)
}

fn stats_json(s: &Stats) -> String {
    let i = &s.input;
    let p = &s.processing;
    let o = &s.output;
    let j = |v: Option<u64>| v.map_or("null".to_string(), |v| v.to_string());
    let js = |v: Option<i64>| v.map_or("null".to_string(), |v| v.to_string());
    format!(
        r#"{{"v":1,"session":"{}","seq":{},"t_us":{},"input":{{"rx_frames":{},"rx_bytes":{},"missing_packets":{},"late_packets":{},"too_late_packets":{},"resend_requests":{},"buffer_packets":{},"ap2_buffer_bytes":{}}},"processing":{{"sync_samples":{},"sync_error_sum":{},"sync_window_sum_us":{},"frames_inserted":{},"frames_deleted":{},"resyncs":{},"late_frame_drops":{},"silence_frames":{},"sync_error_frames":{}}},"output":{{"frames_sent":{},"dac_frames":{},"dac_raw_us":{},"dac_corrected_us":{},"output_breaks":{},"dac_queue_frames":{}}}}}"#,
        s.session,
        s.seq,
        s.t_us,
        j(i.rx_frames),
        j(i.rx_bytes),
        j(i.missing_packets),
        j(i.late_packets),
        j(i.too_late_packets),
        j(i.resend_requests),
        js(i.buffer_packets),
        j(i.ap2_buffer_bytes),
        j(p.sync_samples),
        js(p.sync_error_sum),
        js(p.sync_window_sum_us),
        j(p.frames_inserted),
        j(p.frames_deleted),
        j(p.resyncs),
        j(p.late_frame_drops),
        j(p.silence_frames),
        js(p.sync_error_frames),
        j(o.frames_sent),
        j(o.dac_frames),
        j(o.dac_raw_us),
        j(o.dac_corrected_us),
        j(o.output_breaks),
        j(o.dac_queue_frames),
    )
}

// §5.2 state table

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

#[test]
fn down_stopped_playing_idle() {
    let mut h = Harness::idle();
    assert_eq!(h.state(), PlayerState::Idle);
    h.live("playing", "1");
    assert_eq!(h.state(), PlayerState::Playing);
    h.live("status", "lost");
    assert_eq!(h.state(), PlayerState::Down);
    h.live("status", "offline");
    assert_eq!(h.state(), PlayerState::Stopped);
}

#[test]
fn stalled_via_ticks_only() {
    let mut h = Harness::playing();
    h.ticks(5);
    assert_eq!(h.state(), PlayerState::Playing);
    h.ticks(1);
    assert_eq!(h.state(), PlayerState::Stalled);
    assert_eq!(h.kinds(), vec![Kind::Stalled]);
    assert_eq!(h.events[0].detail, "No statistics for 6 s");
    let health = h.snapshot().health.unwrap();
    assert_eq!(
        (health.level, health.reason.as_str()),
        (health::Level::Faulty, "No statistics for 6 s")
    );
    h.ticks(3);
    assert_eq!(h.snapshot().health.unwrap().reason, "No statistics for 9 s");

    h.events.clear();
    h.stats(|_| {});
    assert_eq!(h.state(), PlayerState::Playing);
    assert_eq!(h.kinds(), vec![Kind::Recovered]);
}

#[test]
fn steady_stats_never_stall() {
    let mut h = Harness::playing();
    for _ in 0..10 {
        h.stats(|_| {});
        h.input(Input::Tick);
    }
    assert_eq!(h.state(), PlayerState::Playing);
    assert!(h.events.is_empty());
}

#[test]
fn stall_clock_starts_when_playback_starts() {
    let mut h = Harness::idle();
    h.ticks(60);
    h.live("playing", "1");
    h.ticks(5);
    assert_eq!(h.state(), PlayerState::Playing);
    h.ticks(1);
    assert_eq!(h.state(), PlayerState::Stalled);
}

#[test]
fn stall_clock_restarts_on_reconnect() {
    let mut h = Harness::playing();
    h.input(Input::Link(LinkEvent::Disconnected));
    h.ticks(30);
    h.connect();
    h.ticks(5);
    assert_eq!(h.state(), PlayerState::Playing);
    h.ticks(1);
    assert_eq!(h.state(), PlayerState::Stalled);
}

#[test]
fn retained_stats_do_not_count_as_arrivals() {
    let mut h = Harness::playing();
    h.ticks(5);
    h.retained("stats", fixtures::STATS);
    h.ticks(1);
    assert_eq!(h.state(), PlayerState::Stalled);
}

#[test]
fn published_stats_interval_sets_the_stall_time() {
    let mut h = Harness::idle();
    let with_interval =
        fixtures::INSTANCE.replace(r#""stats_interval":2"#, r#""stats_interval":1"#);
    h.live("instance", &with_interval);
    h.live("playing", "1");
    h.ticks(2);
    assert_eq!(h.state(), PlayerState::Playing);
    h.ticks(1);
    assert_eq!(h.state(), PlayerState::Stalled);
}

#[test]
fn statistics_off_never_stall() {
    let mut h = Harness::idle();
    let off = fixtures::INSTANCE.replace(r#""stats_interval":2"#, r#""stats_interval":0"#);
    h.live("instance", &off);
    h.live("playing", "1");
    h.ticks(600);
    assert_eq!(h.state(), PlayerState::Playing);
}

#[test]
fn unpublished_stats_interval_never_stalls() {
    let mut h = Harness::idle();
    let old = fixtures::INSTANCE.replace(r#","stats_interval":2"#, "");
    h.live("instance", &old);
    h.live("playing", "1");
    h.ticks(600);
    assert_eq!(h.state(), PlayerState::Playing);
}

#[test]
fn other_topics_are_ignored_while_not_online() {
    let mut h = Harness::new();
    h.connect();
    // Retained values from before a failure.
    h.retained("playing", "1");
    h.retained("clock_status", "not_ready");
    h.retained("device_state", "busy");
    h.retained("status", "lost");
    assert_eq!(h.state(), PlayerState::Down);
    let s = h.snapshot();
    assert_eq!(s.clock_status, None);
    assert_eq!(s.device_state, None);
    assert_eq!(s.health.unwrap().reason, "Connection lost");
    assert!(h.events.is_empty(), "{:?}", h.kinds());
}

// §5.3 restarts

#[test]
fn clean_stop_and_restart() {
    let mut h = Harness::idle();
    h.live("status", "offline");
    h.advance(5.0);
    h.live("status", "online");
    h.live("instance", &instance(INSTANCE_B));
    assert_eq!(h.kinds(), vec![Kind::Stopped, Kind::Restarted]);
}

#[test]
fn crash_after_lost() {
    let mut h = Harness::playing();
    h.live("status", "lost");
    h.live("status", "online");
    h.live("instance", &instance(INSTANCE_B));
    assert_eq!(h.kinds(), vec![Kind::ConnectionLost, Kind::Crashed]);
    assert_eq!(h.events[0].detail, "No clean disconnect, while playing");
    assert_eq!(h.events[0].severity, events::Severity::Error);
}

#[test]
fn fast_restart_that_overwrote_lost() {
    let mut h = Harness::idle();
    h.live("status", "online");
    h.live("instance", &instance(INSTANCE_B));
    assert_eq!(h.kinds(), vec![Kind::Crashed]);
}

#[test]
fn connection_loss_and_back_online() {
    let mut h = Harness::idle();
    h.live("status", "lost");
    h.advance(31.0);
    h.live("status", "online");
    assert_eq!(h.kinds(), vec![Kind::ConnectionLost]);
    h.live("instance", &instance(INSTANCE_A));
    assert_eq!(h.kinds(), vec![Kind::ConnectionLost, Kind::BackOnline]);
    assert_eq!(h.events[1].detail, "Back after 31 s, no restart");
}

#[test]
fn new_instance_clears_history_but_not_events() {
    let mut h = Harness::playing();
    h.stats(|_| {});
    h.stats(|_| {});
    assert_eq!(h.snapshot().history.len(), 2);
    h.live("status", "offline");
    h.live("status", "online");
    h.live("instance", &instance(INSTANCE_B));
    let s = h.snapshot();
    assert!(s.history.is_empty());
    assert!(!s.events.is_empty());
}

#[test]
fn history_is_kept_across_sessions() {
    let mut h = Harness::playing();
    h.stats(|_| {});
    h.live(
        "session_source",
        "0123456789abcdef/Classic/ALAC/44100/S16_LE/2",
    );
    h.live("session_output", "0123456789abcdef/44100/S32_LE/2");
    h.stats(|s| s.session = "0123456789abcdef".into());
    assert_eq!(h.snapshot().history.len(), 1);
}

/// Whether each point in the history has values: `false` is a gap.
fn plotted(h: &Harness) -> Vec<bool> {
    let s = h.snapshot();
    s.history
        .iter()
        .map(|p| p.sync_error_ms.is_some())
        .collect()
}

#[test]
fn idle_is_a_gap_in_the_history() {
    let mut h = Harness::playing();
    h.stats(|_| {});
    h.live("playing", "0");
    // The session's final stats, after playing stopped.
    h.stats(|_| {});
    h.ticks(60);
    h.live("playing", "1");
    h.stats(|_| {});
    assert_eq!(plotted(&h), [true, false, true, false, true]);
}

#[test]
fn stall_is_a_gap_in_the_history() {
    let mut h = Harness::playing();
    h.stats(|_| {});
    h.ticks(60);
    assert_eq!(h.state(), PlayerState::Stalled);
    h.stats(|_| {});
    h.stats(|_| {});
    assert_eq!(plotted(&h), [true, false, true, true]);
}

#[test]
fn lost_player_and_lost_broker_are_gaps_in_the_history() {
    let mut h = Harness::playing();
    h.stats(|_| {});
    h.live("status", "lost");
    h.advance(1.0);
    h.live("status", "online");
    h.stats(|_| {});
    h.input(Input::Link(LinkEvent::Disconnected));
    h.advance(1.0);
    h.connect();
    h.stats(|_| {});
    assert_eq!(plotted(&h), [true, false, true, false, true]);
}

// Playing events

#[test]
fn started_and_stopped_playing() {
    let mut h = Harness::idle();
    h.live("client_name", "Test iPhone");
    h.live("playing", "1");
    h.live("playing", "1");
    h.live("playing", "0");
    assert_eq!(h.kinds(), vec![Kind::StartedPlaying, Kind::StoppedPlaying]);
    assert_eq!(h.events[0].detail, "Test iPhone · ALAC 44.1 kHz");
    assert_eq!(h.events[0].title, "Started playing");
}

#[test]
fn first_playing_value_is_not_an_event() {
    let mut h = Harness::new();
    h.connect();
    h.retained("status", "online");
    h.retained("playing", "1");
    assert!(h.events.is_empty());
}

// Windows, health and dropouts

#[test]
fn stats_are_skipped_until_formats_are_known() {
    let mut h = Harness::new();
    h.connect();
    h.live("status", "online");
    h.live("playing", "1");
    h.stats(|_| {});
    h.stats(|_| {});
    assert!(h.snapshot().figures.is_none());
    h.live("session_source", fixtures::SESSION_SOURCE_CLASSIC);
    h.live("session_output", fixtures::SESSION_OUTPUT);
    h.stats(|_| {});
    assert!(
        h.snapshot().figures.is_none(),
        "first known message is the baseline"
    );
    h.stats(|_| {});
    assert!(h.snapshot().figures.is_some());
}

#[test]
fn clean_playback() {
    let mut h = Harness::playing();
    h.stats(|_| {});
    let s = h.snapshot();
    assert_eq!(s.health.unwrap().level, health::Level::Clean);
    let f = s.figures.unwrap();
    assert!(f.avg_sync_error_ms.is_some());
    assert!(s.smoothed.unwrap().output_fps_corrected.is_some());
    assert_eq!(s.history.len(), 1);
    assert_eq!(s.history[0].level, Some(health::Level::Clean));
}

#[test]
fn dropouts_coalesce_into_one_event() {
    let mut h = Harness::playing();
    h.stats(|s| s.input.missing_packets = Some(4));
    assert_eq!(h.snapshot().health.unwrap().reason, "2 dropouts");
    h.stats(|s| s.input.missing_packets = Some(4));
    assert_eq!(
        h.snapshot().health.unwrap().level,
        health::Level::Clean,
        "2 s rule"
    );
    h.stats(|s| s.input.missing_packets = Some(5));
    assert_eq!(h.kinds(), vec![Kind::Dropouts, Kind::Dropouts]);
    assert_eq!(h.events[0].id, h.events[1].id);
    assert_eq!(h.events[1].title, "3 dropouts");
    let s = h.snapshot();
    let kinds: Vec<_> = s.events.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, vec![Kind::Dropouts, Kind::StartedPlaying]);
    assert_eq!(s.history_faults, 3);
}

#[test]
fn a_window_of_an_old_session_does_not_judge_the_new_one() {
    let mut h = Harness::playing();
    h.stats(|s| s.input.missing_packets = Some(4));
    assert_eq!(h.snapshot().health.unwrap().level, health::Level::Degraded);
    // A new session starts; its first message is only a baseline.
    h.live(
        "session_source",
        "0123456789abcdef/Classic/ALAC/44100/S16_LE/2",
    );
    h.live("session_output", "0123456789abcdef/44100/S32_LE/2");
    h.stats(|s| s.session = "0123456789abcdef".into());
    let s = h.snapshot();
    assert_eq!(s.health.unwrap().level, health::Level::Clean);
    assert!(s.figures.is_some(), "last known figures are still shown");
}

#[test]
fn clock_and_device_conditions() {
    let mut h = Harness::playing();
    h.live("clock_status", "no_master");
    h.live("clock_status", "not_ready");
    h.live("device_state", "busy");
    assert_eq!(h.kinds(), vec![Kind::ClockProblem, Kind::DeviceBusy]);
    assert_eq!(h.events[0].detail, "no master");
    assert_eq!(
        h.snapshot().health.unwrap().reason,
        "AirPlay clock not ready"
    );
    h.live("clock_status", "");
    assert_eq!(h.snapshot().health.unwrap().reason, "Output device busy");
    h.live("device_state", "playing");
    h.stats(|_| {});
    assert_eq!(h.snapshot().health.unwrap().level, health::Level::Clean);
}

#[test]
fn muted_is_not_clean() {
    let mut h = Harness::playing();
    h.live("volume", "-144.00,0.00,0.00,0.00");
    assert_eq!(h.snapshot().health.unwrap().reason, "Muted");
    h.live("volume", "");
    assert_eq!(h.snapshot().health.unwrap().level, health::Level::Clean);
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
    h.stats(|_| {});
    let s = h.snapshot();
    assert_eq!(s.player, "Shairport Sync");
    assert_eq!(s.now_playing.title.as_deref(), Some("A Song"));
    assert_eq!(s.now_playing.client_name.as_deref(), Some("Test iPhone"));
    assert_eq!(
        s.now_playing.source_format.as_deref(),
        Some("ALAC 44.1 kHz")
    );
    assert_eq!(
        s.now_playing.output_format.as_deref(),
        Some("S32_LE 44.1 kHz")
    );
    assert_eq!(s.now_playing.volume, Some(-20.0));
    assert_eq!(s.now_playing.cover_hash.as_ref().map(String::len), Some(16));
    let i = s.instance.as_ref().unwrap();
    assert_eq!(
        (i.version.as_str(), i.backend.as_str(), i.start_time),
        ("5.8.3-dev-...", "alsa", 1766059200)
    );
    assert!(s.last_seen.is_some() && s.last_stats.is_some());

    let json = serde_json::to_string(&s).unwrap();
    assert!(!json.contains(SESSION), "session id leaked: {json}");
    assert!(!json.contains(INSTANCE_A), "instance id leaked");
    assert!(!json.contains("1234"), "pid leaked");
    assert!(!json.contains("\"pid\""));
}

#[test]
fn retained_messages_do_not_update_last_seen() {
    let mut h = Harness::new();
    h.connect();
    h.retained("status", "lost");
    h.retained("title", "Old");
    assert_eq!(h.snapshot().last_seen, None);
    h.live("status", "online");
    assert!(h.snapshot().last_seen.is_some());
}

#[test]
fn malformed_and_unknown_messages_are_dropped() {
    let mut h = Harness::idle();
    h.live("stats", r#"{"v":2,"session":"x"}"#);
    h.live("instance", "{");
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

/// Shairport Sync sends no `stats` while AirPlay 2 is paused, and sets
/// `playing` to 0 then: a pause is IDLE, never STALLED.
#[test]
fn pause_is_idle_and_resume_restarts_the_stall_clock() {
    let mut h = Harness::playing();
    h.ticks(2);
    h.live("playing", "0");
    h.ticks(600);
    assert_eq!(h.state(), PlayerState::Idle);
    h.live("playing", "1");
    h.ticks(5);
    assert_eq!(h.state(), PlayerState::Playing);
    h.ticks(1);
    assert_eq!(h.state(), PlayerState::Stalled);
}

// Two builds of the player (dialect.rs). A `Summary` player has no instance.

/// Ticks past the wait for an `instance`.
const GRACE: u32 = 3;

impl Harness {
    /// A `Summary` player connects, in the order it publishes.
    fn summary_online(&mut self) {
        self.live("active", "0");
        self.live("playing", "0");
        self.live("status", "online");
    }

    fn summary_play(&mut self) {
        self.live("client_name", "Test iPhone");
        self.live("play_start", "--");
        self.live("playing", "1");
        self.live("stream_type", "Classic");
        self.live("ssnc/sdsc", "ALAC/44100/S16_LE/2");
        self.live("ssnc/odsc", "44100/S32_LE/2");
    }

    /// The next statistics, 2 s after the previous ones.
    fn summary_stats(&mut self, missing: u64, player: &str) {
        self.advance(2.0);
        self.live("receiver_statistics", &format!("{missing}/0/0"));
        self.live("player_statistics", player);
    }

    /// Playing, with the baseline and the first figures.
    fn summary_playing() -> Self {
        let mut h = Self::new();
        h.connect();
        h.summary_online();
        h.ticks(GRACE);
        h.summary_play();
        h.summary_stats(0, fixtures::PLAYER_STATISTICS);
        h.summary_stats(0, fixtures::PLAYER_STATISTICS);
        h.events.clear();
        h
    }
}

#[test]
fn summary_player_plays_clean() {
    let h = Harness::summary_playing();
    let s = h.snapshot();
    assert_eq!(s.state, PlayerState::Playing);
    assert_eq!(s.health.unwrap().level, health::Level::Clean);
    assert_eq!(s.now_playing.stream_type, Some(StreamType::Classic));
    assert_eq!(
        s.now_playing.source_format.as_deref(),
        Some("ALAC 44.1 kHz")
    );
    assert_eq!(
        s.now_playing.output_format.as_deref(),
        Some("S32_LE 44.1 kHz")
    );
    assert_eq!(s.history.len(), 1);
    assert_eq!(s.history[0].sync_error_ms, Some(-0.41));
    assert_eq!(s.history[0].min_dac_queue_ms, Some(195.7));
    let sm = s.smoothed.unwrap();
    assert_eq!(sm.min_buffer_ms, Some(1548.5));
    assert!((sm.all_correction_ppm.unwrap() - 22.7).abs() < 1e-9);
}

#[test]
fn summary_player_is_judged_by_the_same_thresholds() {
    let mut h = Harness::summary_playing();
    let mut reason = |missing, player: &str| {
        h.summary_stats(missing, player);
        let v = h.snapshot().health.unwrap();
        (v.level, v.reason)
    };
    use health::Level::*;
    assert_eq!(
        reason(0, "0.00/0.0/10.0/1500.0/0/0"),
        (Degraded, "Output buffer running low".into())
    );
    assert_eq!(
        reason(0, "6.00/0.0/195.0/1500.0/0/0"),
        (Degraded, "Sync error high".into())
    );
    assert_eq!(
        reason(1, "0.00/0.0/195.0/1500.0/1/0"),
        (Degraded, "2 dropouts".into())
    );
    assert_eq!(
        reason(1, "0.00/0.0/195.0/1500.0/1/0"),
        (Clean, "Audio clean".into())
    );
    assert_eq!(h.kinds(), vec![Kind::Dropouts]);
    assert_eq!(h.events[0].detail, "Missing packets, Underruns");
}

#[test]
fn summary_player_stalls_after_three_measured_intervals() {
    let mut h = Harness::summary_playing();
    h.ticks(5);
    assert_eq!(h.state(), PlayerState::Playing);
    h.ticks(1);
    assert_eq!(h.state(), PlayerState::Stalled);
    h.summary_stats(0, fixtures::PLAYER_STATISTICS);
    assert_eq!(h.state(), PlayerState::Playing);
    assert_eq!(h.kinds(), vec![Kind::Stalled, Kind::Recovered]);
}

#[test]
fn summary_player_with_statistics_off_never_stalls() {
    let mut h = Harness::new();
    h.connect();
    h.summary_online();
    h.summary_play();
    h.ticks(600);
    assert_eq!(h.state(), PlayerState::Playing);
}

/// Its `offline` covers a crash, so it can't be shown as a clean stop.
#[test]
fn summary_player_offline_is_down() {
    let mut h = Harness::summary_playing();
    h.live("status", "offline");
    assert_eq!(h.state(), PlayerState::Down);
    assert_eq!(h.kinds(), vec![Kind::ConnectionLost]);
    assert_eq!(
        h.events[0].detail,
        "Stopped, crashed or cut off, while playing"
    );
    h.events.clear();
    h.advance(31.0);
    h.summary_online();
    h.ticks(GRACE);
    assert_eq!(h.state(), PlayerState::Idle);
    assert_eq!(h.kinds(), vec![Kind::BackOnline]);
    assert_eq!(h.events[0].detail, "Back after 31 s");
}

/// Everything a `Counters` player leaves on the broker.
fn leftovers(h: &mut Harness) {
    h.retained("instance", &instance(INSTANCE_A));
    h.retained("session_source", fixtures::SESSION_SOURCE_CLASSIC);
    h.retained("session_output", fixtures::SESSION_OUTPUT);
    h.retained("clock_status", "not_ready");
    h.retained("device_state", "busy");
    h.retained("stats", fixtures::STATS);
}

fn assert_no_leftovers(s: &Snapshot) {
    assert!(s.instance.is_none());
    assert_eq!((&s.clock_status, s.device_state), (&None, None));
}

#[test]
fn counters_player_replaced_by_summary_player() {
    let mut h = Harness::playing();
    h.stats(|_| {});
    h.live("clock_status", "not_ready");
    h.live("device_state", "busy");
    h.live("playing", "0");
    h.live("status", "offline");
    assert_eq!(h.state(), PlayerState::Stopped);
    h.events.clear();

    h.summary_online();
    h.ticks(GRACE);
    let s = h.snapshot();
    assert_eq!(s.state, PlayerState::Idle);
    assert_no_leftovers(&s);
    assert!(s.figures.is_none() && s.history.is_empty());
    assert_eq!(h.kinds(), vec![Kind::Restarted]);

    h.summary_play();
    for _ in 0..5 {
        h.summary_stats(0, fixtures::PLAYER_STATISTICS);
    }
    let s = h.snapshot();
    assert_eq!(s.health.unwrap().level, health::Level::Clean);
    assert_eq!(h.kinds(), vec![Kind::Restarted, Kind::StartedPlaying]);
}

#[test]
fn summary_player_replaced_by_counters_player() {
    let mut h = Harness::summary_playing();
    h.live("status", "offline");
    h.events.clear();
    h.live("status", "online");
    h.live("instance", &instance(INSTANCE_B));
    h.live("playing", "0");
    assert_eq!(h.kinds(), vec![Kind::Restarted, Kind::StoppedPlaying]);
    let s = h.snapshot();
    assert!(s.instance.is_some());
    assert!(s.figures.is_none() && s.history.is_empty());
    h.live("session_source", fixtures::SESSION_SOURCE_CLASSIC);
    h.live("session_output", fixtures::SESSION_OUTPUT);
    h.live("playing", "1");
    h.stats(|_| {});
    h.stats(|_| {});
    assert_eq!(h.snapshot().health.unwrap().level, health::Level::Clean);
    h.ticks(6);
    assert_eq!(h.state(), PlayerState::Stalled);
    h.live("status", "offline");
    assert_eq!(h.state(), PlayerState::Stopped);
}

#[test]
fn summary_player_among_leftovers_when_this_service_starts() {
    let mut h = Harness::new();
    h.connect();
    leftovers(&mut h);
    h.retained("player_statistics", fixtures::PLAYER_STATISTICS);
    h.retained("status", "online");
    h.retained("playing", "1");
    h.ticks(GRACE);
    let s = h.snapshot();
    assert_eq!(s.state, PlayerState::Playing);
    assert_no_leftovers(&s);
    for _ in 0..5 {
        h.summary_stats(0, fixtures::PLAYER_STATISTICS);
    }
    let s = h.snapshot();
    assert_eq!(s.health.as_ref().unwrap().level, health::Level::Clean);
    assert_no_leftovers(&s);
    assert!(h.events.is_empty(), "{:?}", h.kinds());
}

#[test]
fn counters_player_among_leftovers_when_this_service_starts() {
    let mut h = Harness::new();
    h.connect();
    h.retained("player_statistics", fixtures::PLAYER_STATISTICS);
    h.retained("instance", &instance(INSTANCE_A));
    h.retained("session_source", fixtures::SESSION_SOURCE_CLASSIC);
    h.retained("session_output", fixtures::SESSION_OUTPUT);
    h.retained("status", "online");
    h.retained("playing", "1");
    h.stats(|_| {});
    h.stats(|_| {});
    let s = h.snapshot();
    assert!(s.instance.is_some() && s.figures.is_some());
    assert!(h.events.is_empty(), "{:?}", h.kinds());
}

/// The broker sends its retained messages again on every connection.
#[test]
fn leftovers_after_a_reconnection() {
    let mut h = Harness::playing();
    h.live("status", "offline");
    h.summary_online();
    h.summary_play();
    h.summary_stats(0, fixtures::PLAYER_STATISTICS);
    h.summary_stats(0, fixtures::PLAYER_STATISTICS);
    h.input(Input::Link(LinkEvent::Disconnected));
    h.events.clear();
    h.connect();
    h.retained("status", "online");
    leftovers(&mut h);
    h.ticks(GRACE);
    h.summary_stats(0, fixtures::PLAYER_STATISTICS);
    let s = h.snapshot();
    assert_eq!(s.health.as_ref().unwrap().level, health::Level::Clean);
    assert_no_leftovers(&s);
    assert!(h.events.is_empty(), "{:?}", h.kinds());
}

/// A restart of this service must not turn a clean stop into a failure.
#[test]
fn clean_stop_seen_only_as_retained_topics() {
    for instance_first in [true, false] {
        let mut h = Harness::new();
        h.connect();
        if instance_first {
            h.retained("instance", &instance(INSTANCE_A));
        }
        h.retained("status", "offline");
        if !instance_first {
            h.retained("instance", &instance(INSTANCE_A));
        }
        assert_eq!(h.state(), PlayerState::Stopped);
        h.live("status", "online");
        h.live("instance", &instance(INSTANCE_B));
        assert_eq!(h.kinds(), vec![Kind::Restarted]);
    }
}

#[test]
fn a_reconnection_does_not_repeat_a_device_event() {
    let mut h = Harness::playing();
    h.live("device_state", "busy");
    h.input(Input::Link(LinkEvent::Disconnected));
    h.events.clear();
    h.connect();
    h.retained("status", "online");
    h.retained("instance", &instance(INSTANCE_A));
    h.retained("device_state", "busy");
    assert!(h.events.is_empty(), "{:?}", h.kinds());
}
