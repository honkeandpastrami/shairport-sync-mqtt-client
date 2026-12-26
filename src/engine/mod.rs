//! The engine: sole owner of the player model. It consumes link events and
//! ticks one at a time and produces the snapshot and new events.
//!
//! It never reads a clock: the caller passes the time with every input.

pub mod events;
pub mod health;
pub mod history;
pub mod interval;
pub mod msg;
pub mod sessions;
pub mod smooth;
pub mod state;
pub mod summary;
pub mod window;

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::config::{self, Config};
use crate::model::{PlayerStatistics, Stats, Status, StreamType, Volume};
use crate::mqtt::LinkEvent;
use crate::snapshot::{Cover, NowPlaying, Snapshot};
use events::{Event, EventLog, Kind};
use health::{Health, HealthInputs};
use history::{History, Point};
use interval::Interval;
use msg::Msg;
use sessions::SessionStore;
use smooth::{Smoothed, Smoother};
use state::{PlayerState, StateInputs};
use summary::SummaryTracker;
use window::{Figures, WindowTracker};

/// The time of an input, on both clocks.
#[derive(Debug, Clone, Copy)]
pub struct Now {
    /// For durations and ages.
    pub mono: Instant,
    /// For timestamps shown to people.
    pub wall: SystemTime,
}

impl Now {
    fn unix(&self) -> f64 {
        unix(self.wall)
    }
}

fn unix(t: SystemTime) -> f64 {
    t.duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Link(LinkEvent),
    /// Once a second: re-evaluates time-based state (STALLED).
    Tick,
}

/// The parts of the configuration the engine uses.
#[derive(Debug, Clone)]
pub struct Settings {
    pub topic: String,
    pub player_name: String,
    pub history_window: Duration,
    pub events_show: usize,
    pub thresholds: config::Health,
}

impl From<&Config> for Settings {
    fn from(c: &Config) -> Self {
        Self {
            topic: c.player.topic.clone(),
            player_name: c.player.name.clone(),
            history_window: Duration::from_secs(c.history.window_secs),
            events_show: c.events.show,
            thresholds: c.health.clone(),
        }
    }
}

#[derive(Debug)]
pub struct Engine {
    settings: Settings,

    connected: bool,
    connected_at: Option<Instant>,

    status: Option<Status>,
    /// Since when the player is offline.
    offline_since: Option<Instant>,
    active: Option<bool>,
    playing: Option<bool>,
    playing_since: Option<Instant>,

    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    client_name: Option<String>,
    volume: Option<Volume>,
    cover: Option<Arc<Cover>>,

    stream_type: Option<StreamType>,
    source_format: Option<String>,
    output_format: Option<String>,

    /// For a player that sends raw counters.
    sessions: SessionStore,
    windows: WindowTracker,
    /// Its latest session. `None` once the other kind sends statistics.
    counters_session: Option<String>,
    /// For a player that sends ready-made figures.
    summary: SummaryTracker,
    interval: Interval,

    /// Session of the latest statistics.
    stats_session: Option<String>,
    figures: Option<Figures>,
    smoother: Smoother,
    smoothed: Option<Smoothed>,

    last_stats_at: Option<Instant>,
    last_stats_wall: Option<SystemTime>,
    last_seen_wall: Option<SystemTime>,

    history: History,
    events: EventLog,
    /// At the end of the previous step.
    last_state: PlayerState,
}

impl Engine {
    /// `events` are the persisted events, oldest first.
    pub fn new(settings: Settings, events: Vec<Event>) -> Self {
        Self {
            history: History::new(settings.history_window),
            events: EventLog::new(settings.events_show, events),
            settings,
            connected: false,
            connected_at: None,
            status: None,
            offline_since: None,
            active: None,
            playing: None,
            playing_since: None,
            title: None,
            artist: None,
            album: None,
            client_name: None,
            volume: None,
            cover: None,
            stream_type: None,
            source_format: None,
            output_format: None,
            sessions: SessionStore::default(),
            windows: WindowTracker::default(),
            counters_session: None,
            summary: SummaryTracker::default(),
            interval: Interval::default(),
            stats_session: None,
            figures: None,
            smoother: Smoother::default(),
            smoothed: None,
            last_stats_at: None,
            last_stats_wall: None,
            last_seen_wall: None,
            last_state: PlayerState::Unknown,
        }
    }

    /// Applies one input. Returns the events it produced, new or updated,
    /// for persistence.
    pub fn step(&mut self, input: Input, now: Now) -> Vec<Event> {
        let mut out = Vec::new();
        match input {
            Input::Link(LinkEvent::Connected) => {
                self.connected = true;
                self.connected_at = Some(now.mono);
                self.interval.pause();
            }
            Input::Link(LinkEvent::Disconnected) => {
                self.connected = false;
                out.push(self.event(
                    Kind::MonitorDisconnected,
                    now,
                    "Monitor disconnected",
                    "Lost the connection to the MQTT broker",
                ));
            }
            Input::Link(LinkEvent::Publish {
                topic,
                payload,
                retain,
            }) => {
                match msg::parse(&self.settings.topic, &topic, &payload) {
                    Ok(Some(m)) => {
                        // A retained message delivered on subscribing may be
                        // old: it says nothing about when the player was
                        // last heard from.
                        if !retain {
                            self.last_seen_wall = Some(now.wall);
                        }
                        self.apply(m, retain, now, &mut out);
                    }
                    Ok(None) => {}
                    Err(e) => tracing::warn!("dropping message: {e}"),
                }
            }
            Input::Tick => {}
        }
        self.history.trim(now.mono);
        self.report_changes(now, &mut out);
        out
    }

    fn apply(&mut self, m: Msg, retain: bool, now: Now, out: &mut Vec<Event>) {
        match m {
            Msg::Status(s) => self.apply_status(s, retain, now, out),
            Msg::Active(a) => self.active = Some(a),
            Msg::Playing(p) => self.apply_playing(p, retain, now, out),
            Msg::SessionSource(s) => {
                if !retain {
                    // Now playing. Formats of the player before are outdated.
                    self.counters_session = Some(s.session.clone());
                    (self.source_format, self.output_format) = (None, None);
                }
                self.sessions.set_source(s);
            }
            Msg::SessionOutput(o) => self.sessions.set_output(o),
            Msg::StreamType(t) => self.stream_type = t,
            Msg::SourceFormat(f) => self.source_format = f,
            Msg::OutputFormat(f) => self.output_format = f,
            // Statistics of the past say nothing about now, and may come from
            // a player that another one has replaced.
            Msg::Stats(_)
            | Msg::PlayerStatistics(_)
            | Msg::ReceiverStatistics(_)
            | Msg::InputCount(_)
            | Msg::PlayStart
                if retain => {}
            Msg::Stats(s) => self.apply_stats(*s, now, out),
            Msg::PlayerStatistics(p) => self.apply_player_statistics(p, now, out),
            Msg::ReceiverStatistics(r) => self.summary.on_receiver(r),
            Msg::InputCount(c) => self.summary.on_input_count(c),
            Msg::PlayStart => {
                self.summary.on_play_start();
                self.interval.pause();
            }
            Msg::Title(t) => self.title = t,
            Msg::Artist(a) => self.artist = a,
            Msg::Album(a) => self.album = a,
            Msg::ClientName(c) => self.client_name = c,
            Msg::Volume(v) => self.volume = v,
            Msg::Cover(data) => {
                self.cover = if data.is_empty() {
                    None
                } else {
                    let cover = Cover::new(data);
                    if cover.is_none() {
                        tracing::warn!("dropping cover: not a JPEG or PNG image");
                    }
                    cover.map(Arc::new)
                };
            }
        }
    }

    fn apply_status(&mut self, s: Status, retain: bool, now: Now, out: &mut Vec<Event>) {
        let previous = self.status.replace(s);
        let changed = previous != Some(s);
        match s {
            Status::Offline if changed => {
                self.offline_since = Some(now.mono);
                // What it played is over, whatever it says when it is back.
                let was_playing = self.playing.take() == Some(true);
                // The first status seen is the current state, not a change.
                if previous.is_some() {
                    let detail = if was_playing {
                        "Stopped, crashed or cut off, while playing"
                    } else {
                        "Stopped, crashed or cut off"
                    };
                    out.push(self.event(Kind::ConnectionLost, now, "Connection lost", detail));
                }
            }
            Status::Offline => {}
            Status::Online => {
                if changed || !retain {
                    // It may be another player, or one with other settings.
                    self.interval = Interval::default();
                    self.stats_session = None;
                }
                if let Some(since) = self.offline_since.take() {
                    let outage = now.mono.saturating_duration_since(since);
                    let detail = format!("Back after {}", duration_text(outage));
                    out.push(self.event(Kind::BackOnline, now, "Back online", detail));
                }
            }
        }
    }

    fn apply_playing(&mut self, playing: bool, retain: bool, now: Now, out: &mut Vec<Event>) {
        if retain && self.status == Some(Status::Offline) {
            return; // From before it went offline.
        }
        let previous = self.playing.replace(playing);
        if previous != Some(playing) {
            self.interval.pause();
        }
        if playing && previous != Some(true) {
            self.playing_since = Some(now.mono);
        }
        // The first value seen is the current state, not a change.
        if self.status != Some(Status::Online) || previous.is_none() || previous == Some(playing) {
            return;
        }
        if playing {
            let detail = [self.client_name.clone(), self.source_format()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
            out.push(self.event(Kind::StartedPlaying, now, "Started playing", detail));
        } else {
            out.push(self.event(Kind::StoppedPlaying, now, "Stopped playing", ""));
        }
    }

    fn apply_stats(&mut self, stats: Stats, now: Now, out: &mut Vec<Event>) {
        self.stats_arrived(now);
        self.stats_session = Some(stats.session.clone());
        self.counters_session = Some(stats.session.clone());
        let Some(formats) = self.sessions.formats(&stats.session) else {
            tracing::debug!("skipping stats: session formats not known yet");
            return;
        };
        if let Some(figures) = self.windows.push(stats, &formats) {
            self.apply_figures(figures, now, out);
        }
    }

    fn apply_player_statistics(&mut self, p: PlayerStatistics, now: Now, out: &mut Vec<Event>) {
        let window_secs = self.stats_arrived(now).unwrap_or(0.0);
        let figures = self.summary.push(p, window_secs);
        self.stats_session = Some(self.summary.session());
        self.counters_session = None;
        if let Some(figures) = figures {
            self.apply_figures(figures, now, out);
        }
    }

    /// Returns the seconds the statistics cover, if known.
    fn stats_arrived(&mut self, now: Now) -> Option<f64> {
        self.last_stats_at = Some(now.mono);
        self.last_stats_wall = Some(now.wall);
        self.interval.arrived(now.mono)
    }

    fn apply_figures(&mut self, figures: Figures, now: Now, out: &mut Vec<Event>) {
        let faults = figures.faults;
        self.smoothed = Some(self.smoother.push(&figures));
        self.figures = Some(figures);
        let level = self.health(now).map(|h| h.level);
        self.history.push(Point {
            at: now.mono,
            ts: now.unix(),
            sync_error_ms: self.figures.as_ref().and_then(|f| f.sync_error_ms),
            min_dac_queue_ms: self.figures.as_ref().and_then(|f| f.min_dac_queue_ms),
            level,
            faults: faults.total(),
        });
        if faults.total() > 0 {
            out.push(self.events.dropouts(&faults, now.mono, now.unix() as i64));
        }
    }

    /// Reports changes of state as events.
    fn report_changes(&mut self, now: Now, out: &mut Vec<Event>) {
        let state = self.state(now);
        let previous = std::mem::replace(&mut self.last_state, state);

        // Time not playing is a gap in the plot. It is marked at both ends,
        // because a session's last stats can arrive after playing stops. A
        // stall ends with stats, which are already in the history by now.
        let playing = |s: PlayerState| s == PlayerState::Playing;
        if playing(state) != playing(previous) && previous != PlayerState::Stalled {
            self.history.push_gap(now.mono, now.unix());
        }

        if state == PlayerState::Stalled && previous != PlayerState::Stalled {
            let secs = self.stats_silence(now).as_secs();
            out.push(self.event(
                Kind::Stalled,
                now,
                "Stalled",
                format!("No statistics for {secs} s"),
            ));
        }
        if previous == PlayerState::Stalled && state != PlayerState::Stalled {
            out.push(self.event(Kind::Recovered, now, "Recovered", "Statistics resumed"));
        }
    }

    fn event(&mut self, kind: Kind, now: Now, title: &str, detail: impl Into<String>) -> Event {
        self.events.push(kind, now.unix() as i64, title, detail)
    }

    /// Time since statistics last arrived, or since they could first
    /// be expected (playback started, broker connected), whichever is latest.
    fn stats_silence(&self, now: Now) -> Duration {
        [self.last_stats_at, self.playing_since, self.connected_at]
            .into_iter()
            .flatten()
            .max()
            .map_or(Duration::ZERO, |t| now.mono.saturating_duration_since(t))
    }

    fn state(&self, now: Now) -> PlayerState {
        state::evaluate(&StateInputs {
            connected: self.connected,
            status: self.status,
            playing: self.playing == Some(true),
            stats_interval: self.interval.secs(),
            stats_silence: self.stats_silence(now),
        })
    }

    fn health(&self, now: Now) -> Option<Health> {
        let state = self.state(now);
        health::health(&HealthInputs {
            state,
            stats_silence: self.stats_silence(now),
            muted: self.volume.is_some_and(|v| v.is_muted()),
            // Only a window of the session playing now says anything about now.
            window: self
                .figures
                .as_ref()
                .filter(|f| Some(&f.session) == self.stats_session.as_ref()),
            thresholds: &self.settings.thresholds,
        })
    }

    /// Formats come from raw metadata, if published. Otherwise a player that
    /// sends raw counters describes its session.
    fn source_format(&self) -> Option<String> {
        self.source_format.clone().or_else(|| {
            let session = self.counters_session.as_ref()?;
            Some(self.sessions.source(session)?.describe())
        })
    }

    fn output_format(&self) -> Option<String> {
        self.output_format.clone().or_else(|| {
            let session = self.counters_session.as_ref()?;
            Some(self.sessions.formats(session)?.output.describe())
        })
    }

    pub fn snapshot(&self, now: Now) -> Snapshot {
        Snapshot {
            at: now.unix(),
            player: self.settings.player_name.clone(),
            state: self.state(now),
            health: self.health(now),
            broker_connected: self.connected,
            now_playing: NowPlaying {
                title: self.title.clone(),
                artist: self.artist.clone(),
                album: self.album.clone(),
                client_name: self.client_name.clone(),
                stream_type: self.stream_type,
                source_format: self.source_format(),
                output_format: self.output_format(),
                volume: self.volume.map(|v| v.airplay),
                muted: self.volume.is_some_and(|v| v.is_muted()),
                cover_hash: self.cover.as_ref().map(|c| c.hash.clone()),
            },
            figures: self.figures.clone(),
            smoothed: self.smoothed.clone(),
            history_faults: self.history.faults(),
            history_window_secs: self.settings.history_window.as_secs(),
            history: self.history.points().cloned().collect(),
            events: self.events.recent().cloned().collect(),
            last_seen: self.last_seen_wall.map(unix),
            last_stats: self.last_stats_wall.map(unix),
            cover: self.cover.clone(),
        }
    }
}

/// e.g. "31 s", "4 min", "2 h 5 min".
fn duration_text(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min", s / 60),
        _ => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

#[cfg(test)]
mod tests;

impl From<LinkEvent> for Input {
    fn from(e: LinkEvent) -> Self {
        Self::Link(e)
    }
}
