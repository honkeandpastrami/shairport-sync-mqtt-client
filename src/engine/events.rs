//! Event log kept by the engine (spec §6.6): the recent events, and
//! coalescing of consecutive dropouts.

use std::collections::{BTreeSet, VecDeque};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::window::Faults;

/// Faulty windows this close to the previous one update its event.
pub const DROPOUT_COALESCE: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    StartedPlaying,
    StoppedPlaying,
    Stalled,
    Recovered,
    Dropouts,
    ConnectionLost,
    Stopped,
    BackOnline,
    Restarted,
    Crashed,
    ClockProblem,
    DeviceBusy,
    MonitorDisconnected,
}

impl Kind {
    pub fn severity(self) -> Severity {
        match self {
            Self::StartedPlaying | Self::Recovered | Self::BackOnline => Severity::Ok,
            Self::StoppedPlaying | Self::Stopped | Self::Restarted => Severity::Info,
            Self::Stalled
            | Self::Dropouts
            | Self::ClockProblem
            | Self::DeviceBusy
            | Self::MonitorDisconnected => Severity::Warn,
            Self::ConnectionLost | Self::Crashed => Severity::Error,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Ok,
    Info,
    Warn,
    Error,
}

/// One event, as persisted (one JSON line) and shown. A coalesced event is
/// written again with the same `id`; the latest line wins.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: u64,
    /// Unix seconds.
    pub ts: i64,
    pub kind: Kind,
    pub severity: Severity,
    pub title: String,
    pub detail: String,
}

#[derive(Debug)]
struct OpenDropouts {
    id: u64,
    last_window: Instant,
    count: u64,
    kinds: BTreeSet<&'static str>,
}

#[derive(Debug)]
pub struct EventLog {
    show: usize,
    /// Newest last.
    recent: VecDeque<Event>,
    next_id: u64,
    dropouts: Option<OpenDropouts>,
}

impl EventLog {
    /// `loaded` are previously persisted events, oldest first.
    pub fn new(show: usize, loaded: Vec<Event>) -> Self {
        let next_id = loaded.iter().map(|e| e.id + 1).max().unwrap_or(0);
        let skip = loaded.len().saturating_sub(show);
        Self {
            show,
            recent: loaded.into_iter().skip(skip).collect(),
            next_id,
            dropouts: None,
        }
    }

    /// Newest first.
    pub fn recent(&self) -> impl Iterator<Item = &Event> {
        self.recent.iter().rev()
    }

    pub fn push(
        &mut self,
        kind: Kind,
        ts: i64,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) -> Event {
        let event = Event {
            id: self.next_id,
            ts,
            kind,
            severity: kind.severity(),
            title: title.into(),
            detail: detail.into(),
        };
        self.next_id += 1;
        self.recent.push_back(event.clone());
        if self.recent.len() > self.show {
            self.recent.pop_front();
        }
        event
    }

    /// A window with audible faults: a new event, or an update of the open
    /// one when the previous faulty window was within [`DROPOUT_COALESCE`].
    pub fn dropouts(&mut self, faults: &Faults, now: Instant, ts: i64) -> Event {
        let open = self
            .dropouts
            .take()
            .filter(|d| now.saturating_duration_since(d.last_window) <= DROPOUT_COALESCE);
        let (id, count, kinds) = match open {
            Some(mut d) => {
                d.count += faults.total();
                d.kinds.extend(faults.kinds());
                (Some(d.id), d.count, d.kinds)
            }
            None => (None, faults.total(), faults.kinds().into_iter().collect()),
        };
        let s = if count == 1 { "" } else { "s" };
        let title = format!("{count} dropout{s}");
        let detail = kinds.iter().copied().collect::<Vec<_>>().join(", ");
        let event = match id.and_then(|id| self.recent.iter_mut().find(|e| e.id == id)) {
            Some(e) => {
                e.title = title;
                e.detail = detail;
                e.clone()
            }
            // New, or the open event already scrolled out of the recent list.
            None => match id {
                Some(id) => Event {
                    id,
                    ts,
                    kind: Kind::Dropouts,
                    severity: Severity::Warn,
                    title,
                    detail,
                },
                None => self.push(Kind::Dropouts, ts, title, detail),
            },
        };
        self.dropouts = Some(OpenDropouts {
            id: event.id,
            last_window: now,
            count,
            kinds,
        });
        event
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn faults(missing: u64, breaks: u64) -> Faults {
        Faults {
            missing_packets: Some(missing),
            resyncs: Some(0),
            late_frame_drops: Some(0),
            output_breaks: Some(breaks),
        }
    }

    #[test]
    fn push_keeps_the_last_shown_newest_first() {
        let mut log = EventLog::new(2, vec![]);
        for (i, kind) in [Kind::StartedPlaying, Kind::StoppedPlaying, Kind::Crashed]
            .into_iter()
            .enumerate()
        {
            log.push(kind, i as i64, "t", "d");
        }
        let kinds: Vec<_> = log.recent().map(|e| e.kind).collect();
        assert_eq!(kinds, vec![Kind::Crashed, Kind::StoppedPlaying]);
        assert_eq!(log.recent().next().unwrap().severity, Severity::Error);
    }

    #[test]
    fn ids_continue_after_loaded_events() {
        let loaded = vec![Event {
            id: 41,
            ts: 0,
            kind: Kind::Stopped,
            severity: Severity::Info,
            title: "t".into(),
            detail: String::new(),
        }];
        let mut log = EventLog::new(8, loaded);
        assert_eq!(log.push(Kind::Restarted, 1, "t", "").id, 42);
        assert_eq!(log.recent().count(), 2);
    }

    #[test]
    fn consecutive_dropouts_coalesce() {
        let t0 = Instant::now();
        let mut log = EventLog::new(8, vec![]);
        let first = log.dropouts(&faults(2, 0), t0, 100);
        assert_eq!(
            (first.title.as_str(), first.detail.as_str()),
            ("2 dropouts", "Missing packets")
        );
        let second = log.dropouts(&faults(0, 1), t0 + Duration::from_secs(50), 150);
        assert_eq!(second.id, first.id);
        assert_eq!(second.ts, 100, "keeps the time of the first window");
        assert_eq!(second.title, "3 dropouts");
        assert_eq!(second.detail, "Missing packets, Underruns");
        assert_eq!(log.recent().count(), 1);
        assert_eq!(log.recent().next().unwrap().title, "3 dropouts");
    }

    #[test]
    fn dropouts_after_a_gap_are_a_new_event() {
        let t0 = Instant::now();
        let mut log = EventLog::new(8, vec![]);
        let first = log.dropouts(&faults(1, 0), t0, 100);
        assert_eq!(first.title, "1 dropout");
        let second = log.dropouts(&faults(1, 0), t0 + Duration::from_secs(61), 161);
        assert_ne!(second.id, first.id);
        assert_eq!(second.title, "1 dropout");
        assert_eq!(log.recent().count(), 2);
    }

    #[test]
    fn coalescing_measures_from_the_latest_faulty_window() {
        let t0 = Instant::now();
        let mut log = EventLog::new(8, vec![]);
        let first = log.dropouts(&faults(1, 0), t0, 0);
        log.dropouts(&faults(1, 0), t0 + Duration::from_secs(40), 40);
        let third = log.dropouts(&faults(1, 0), t0 + Duration::from_secs(90), 90);
        assert_eq!(third.id, first.id);
        assert_eq!(third.title, "3 dropouts");
    }

    #[test]
    fn coalesced_event_is_updated_even_after_other_events() {
        let t0 = Instant::now();
        let mut log = EventLog::new(8, vec![]);
        let first = log.dropouts(&faults(1, 0), t0, 0);
        log.push(Kind::Stalled, 5, "Stalled", "");
        let again = log.dropouts(&faults(1, 0), t0 + Duration::from_secs(10), 10);
        assert_eq!(again.id, first.id);
        let titles: Vec<_> = log.recent().map(|e| e.title.clone()).collect();
        assert_eq!(titles, vec!["Stalled", "2 dropouts"]);
    }
}
