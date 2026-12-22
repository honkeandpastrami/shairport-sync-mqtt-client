//! The engine: sole owner of the player model. It consumes link events and
//! ticks one at a time and produces the snapshot and new events.
//!
//! It never reads a clock: the caller passes the time with every input.

pub mod events;
pub mod health;
pub mod history;
pub mod msg;
pub mod restarts;
pub mod sessions;
pub mod smooth;
pub mod state;
pub mod window;

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::config::{self, Config};
use crate::model::{ClockStatus, DeviceState, Instance, Stats, Status, Volume};
use crate::mqtt::LinkEvent;
use crate::snapshot::{Cover, InstanceInfo, NowPlaying, Snapshot};
use events::{Event, EventLog, Kind};
use health::{Health, HealthInputs};
use history::{History, Point};
use msg::Msg;
use restarts::{Observation, RestartTracker};
use sessions::SessionStore;
use smooth::{Smoothed, Smoother};
use state::{PlayerState, StateInputs};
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

/// Conditions whose changes are reported as events.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Conditions {
    state: PlayerState,
    clock_problem: bool,
    device_busy: bool,
}

#[derive(Debug)]
pub struct Engine {
    settings: Settings,

    connected: bool,
    connected_at: Option<Instant>,

    status: Option<Status>,
    instance: Option<Instance>,
    active: Option<bool>,
    playing: Option<bool>,
    playing_since: Option<Instant>,
    clock: Option<ClockStatus>,
    device: Option<DeviceState>,

    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    client_name: Option<String>,
    volume: Option<Volume>,
    cover: Option<Arc<Cover>>,

    sessions: SessionStore,
    /// Session of the latest `session_source`: what is playing now.
    source_session: Option<String>,
    /// Session of the latest `stats`.
    stats_session: Option<String>,
    windows: WindowTracker,
    figures: Option<Figures>,
    smoother: Smoother,
    smoothed: Option<Smoothed>,

    last_stats_at: Option<Instant>,
    last_stats_wall: Option<SystemTime>,
    last_seen_wall: Option<SystemTime>,

    history: History,
    events: EventLog,
    restarts: RestartTracker,
    conditions: Conditions,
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
            instance: None,
            active: None,
            playing: None,
            playing_since: None,
            clock: None,
            device: None,
            title: None,
            artist: None,
            album: None,
            client_name: None,
            volume: None,
            cover: None,
            sessions: SessionStore::default(),
            source_session: None,
            stats_session: None,
            windows: WindowTracker::default(),
            figures: None,
            smoother: Smoother::default(),
            smoothed: None,
            last_stats_at: None,
            last_stats_wall: None,
            last_seen_wall: None,
            restarts: RestartTracker::default(),
            conditions: Conditions {
                state: PlayerState::Unknown,
                clock_problem: false,
                device_busy: false,
            },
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
            Msg::Status(s) => {
                if let Some(obs) = self.restarts.on_status(s, now.mono) {
                    out.push(self.observation(obs, now));
                }
                self.status = Some(s);
            }
            Msg::Instance(i) => self.apply_instance(i, now, out),
            Msg::Active(a) => self.active = Some(a),
            Msg::Playing(p) => self.apply_playing(p, now, out),
            Msg::SessionSource(s) => {
                self.source_session = Some(s.session.clone());
                self.sessions.set_source(s);
            }
            Msg::SessionOutput(o) => self.sessions.set_output(o),
            Msg::ClockStatus(c) => self.clock = c,
            Msg::DeviceState(d) => self.device = d,
            Msg::Stats(s) => self.apply_stats(*s, retain, now, out),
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

    fn apply_instance(&mut self, i: Instance, now: Now, out: &mut Vec<Event>) {
        if self.restarts.is_new_instance(&i.instance) {
            self.history.clear();
            self.windows.reset();
            self.smoother.reset();
        }
        if let Some(obs) = self.restarts.on_instance(&i.instance, now.mono) {
            out.push(self.observation(obs, now));
        }
        if i.stats_interval.is_none() {
            tracing::warn!(
                "Shairport Sync doesn't publish stats_interval; stall detection is off until it does"
            );
        }
        self.instance = Some(i);
    }

    fn apply_playing(&mut self, playing: bool, now: Now, out: &mut Vec<Event>) {
        let previous = self.playing.replace(playing);
        if playing && previous != Some(true) {
            self.playing_since = Some(now.mono);
        }
        // Retained values may predate a failure (§5.2), and the first value
        // seen is the current state, not a change.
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

    fn apply_stats(&mut self, stats: Stats, retain: bool, now: Now, out: &mut Vec<Event>) {
        if !retain {
            self.last_stats_at = Some(now.mono);
            self.last_stats_wall = Some(now.wall);
        }
        self.stats_session = Some(stats.session.clone());
        let Some(formats) = self.sessions.formats(&stats.session) else {
            tracing::debug!("skipping stats: session formats not known yet");
            return;
        };
        let Some(figures) = self.windows.push(stats, &formats) else {
            return;
        };
        let faults = figures.faults;
        self.smoothed = Some(self.smoother.push(&figures));
        self.figures = Some(figures);
        let level = self.health(now).map(|h| h.level);
        self.history.push(Point {
            at: now.mono,
            ts: now.unix(),
            sync_error_ms: self.figures.as_ref().and_then(|f| f.avg_sync_error_ms),
            min_dac_queue_ms: self.figures.as_ref().and_then(|f| f.min_dac_queue_ms),
            max_dac_queue_ms: self.figures.as_ref().and_then(|f| f.max_dac_queue_ms),
            level,
            faults: faults.total(),
        });
        if faults.total() > 0 {
            out.push(self.events.dropouts(&faults, now.mono, now.unix() as i64));
        }
    }

    /// Reports changes of state and of conditions as events.
    fn report_changes(&mut self, now: Now, out: &mut Vec<Event>) {
        let state = self.state(now);
        let online = self.status == Some(Status::Online);
        let current = Conditions {
            state,
            clock_problem: online && self.clock.as_ref().is_some_and(|c| !c.is_ok()),
            device_busy: online && self.device == Some(DeviceState::Busy),
        };
        let previous = std::mem::replace(&mut self.conditions, current);

        // Time not playing is a gap in the plot. It is marked at both ends,
        // because a session's last stats can arrive after playing stops. A
        // stall ends with stats, which are already in the history by now.
        let playing = |c: Conditions| c.state == PlayerState::Playing;
        if playing(current) != playing(previous) && previous.state != PlayerState::Stalled {
            self.history.push_gap(now.mono, now.unix());
        }

        if current.state == PlayerState::Stalled && previous.state != PlayerState::Stalled {
            let secs = self.stats_silence(now).as_secs();
            out.push(self.event(
                Kind::Stalled,
                now,
                "Stalled",
                format!("No statistics for {secs} s"),
            ));
        }
        if previous.state == PlayerState::Stalled && current.state != PlayerState::Stalled {
            out.push(self.event(Kind::Recovered, now, "Recovered", "Statistics resumed"));
        }
        if current.clock_problem && !previous.clock_problem {
            let detail = self
                .clock
                .as_ref()
                .map(ClockStatus::describe)
                .unwrap_or_default();
            out.push(self.event(Kind::ClockProblem, now, "AirPlay clock not ready", detail));
        }
        if current.device_busy && !previous.device_busy {
            out.push(self.event(
                Kind::DeviceBusy,
                now,
                "Output device busy",
                "Another program holds the device",
            ));
        }
    }

    fn observation(&mut self, obs: Observation, now: Now) -> Event {
        match obs {
            Observation::ConnectionLost => {
                let detail = if self.playing == Some(true) {
                    "No clean disconnect, while playing"
                } else {
                    "No clean disconnect"
                };
                self.event(Kind::ConnectionLost, now, "Connection lost", detail)
            }
            Observation::Stopped => self.event(Kind::Stopped, now, "Stopped", "Clean stop"),
            Observation::BackOnline { outage } => self.event(
                Kind::BackOnline,
                now,
                "Back online",
                format!("Back after {}, no restart", duration_text(outage)),
            ),
            Observation::Restarted => self.event(
                Kind::Restarted,
                now,
                "Restarted",
                "Clean stop, then started again",
            ),
            Observation::Crashed => self.event(
                Kind::Crashed,
                now,
                "Crashed",
                "Started again without a clean stop",
            ),
        }
    }

    fn event(&mut self, kind: Kind, now: Now, title: &str, detail: impl Into<String>) -> Event {
        self.events.push(kind, now.unix() as i64, title, detail)
    }

    /// Shairport Sync's `stats_interval`, from `instance`; `0` (no stall
    /// detection) until a player that publishes it is seen.
    fn stats_interval(&self) -> f64 {
        self.instance
            .as_ref()
            .and_then(|i| i.stats_interval)
            .unwrap_or(0.0)
    }

    /// Time since a `stats` message last arrived, or since one could first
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
            stats_interval: self.stats_interval(),
            stats_silence: self.stats_silence(now),
        })
    }

    fn health(&self, now: Now) -> Option<Health> {
        let state = self.state(now);
        health::health(&HealthInputs {
            state,
            stats_silence: self.stats_silence(now),
            clock: self.clock.as_ref(),
            device: self.device,
            muted: self.volume.is_some_and(|v| v.is_muted()),
            // Only a window of the session playing now says anything about now.
            window: self
                .figures
                .as_ref()
                .filter(|f| Some(&f.session) == self.stats_session.as_ref()),
            thresholds: &self.settings.thresholds,
        })
    }

    fn source_format(&self) -> Option<String> {
        let session = self.source_session.as_ref()?;
        Some(self.sessions.source(session)?.describe())
    }

    pub fn snapshot(&self, now: Now) -> Snapshot {
        let online = self.status == Some(Status::Online);
        let formats = self
            .source_session
            .as_ref()
            .and_then(|s| self.sessions.formats(s));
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
                stream_type: self
                    .source_session
                    .as_ref()
                    .and_then(|s| self.sessions.source(s))
                    .map(|s| s.stream_type),
                source_format: self.source_format(),
                output_format: formats.map(|f| f.output.describe()),
                volume: self.volume.map(|v| v.airplay),
                muted: self.volume.is_some_and(|v| v.is_muted()),
                cover_hash: self.cover.as_ref().map(|c| c.hash.clone()),
            },
            instance: self.instance.as_ref().map(|i| InstanceInfo {
                start_time: i.start_time,
                version: i.version.clone(),
                backend: i.backend.clone(),
            }),
            // Other topics only describe the player while it is online.
            clock_status: self.clock.as_ref().filter(|_| online).map(|c| c.0.clone()),
            device_state: self.device.filter(|_| online),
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
