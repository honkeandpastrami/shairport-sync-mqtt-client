//! Restarts, crashes and lost connections (MQTT-RECEIVER.md §5.3).
//!
//! Shairport Sync publishes `status` = `online` and then `instance` on every
//! connect, so whether an `online` after `lost` was a reconnection or a
//! crash is only known once the following `instance` arrives.

use std::time::{Duration, Instant};

use crate::model::Status;

#[derive(Debug, Clone, PartialEq)]
pub enum Observation {
    ConnectionLost,
    Stopped,
    /// Same instance came back after `lost`.
    BackOnline {
        outage: Duration,
    },
    /// New instance after a clean stop.
    Restarted,
    /// New instance in any other case.
    Crashed,
}

#[derive(Debug, Default)]
pub struct RestartTracker {
    instance: Option<String>,
    status: Option<Status>,
    /// The latest `offline` or `lost` since the current instance was seen.
    down: Option<Status>,
    lost_at: Option<Instant>,
    /// `online` arrived after `lost`; resolved by the next `instance`.
    pending_back_online: Option<Instant>,
}

impl RestartTracker {
    /// The first status seen after this service starts is the current
    /// state, not a change, and reports nothing.
    pub fn on_status(&mut self, status: Status, now: Instant) -> Option<Observation> {
        let previous = self.status.replace(status);
        if previous == Some(status) {
            return None;
        }
        match status {
            Status::Lost => {
                self.down = Some(Status::Lost);
                self.lost_at = Some(now);
                previous.map(|_| Observation::ConnectionLost)
            }
            Status::Offline => {
                self.down = Some(Status::Offline);
                self.lost_at = None;
                previous.map(|_| Observation::Stopped)
            }
            Status::Online => {
                self.pending_back_online = self.lost_at.take();
                None
            }
        }
    }

    /// The first instance seen after this service starts reports nothing.
    pub fn on_instance(&mut self, instance: &str, now: Instant) -> Option<Observation> {
        let Some(known) = &self.instance else {
            self.record(instance);
            return None;
        };
        if known == instance {
            return self
                .pending_back_online
                .take()
                .map(|lost_at| Observation::BackOnline {
                    outage: now.saturating_duration_since(lost_at),
                });
        }
        let observation = if self.down == Some(Status::Offline) {
            Observation::Restarted
        } else {
            Observation::Crashed
        };
        self.record(instance);
        Some(observation)
    }

    /// Whether `instance` differs from the one known.
    pub fn is_new_instance(&self, instance: &str) -> bool {
        self.instance.as_deref() != Some(instance)
    }

    fn record(&mut self, instance: &str) {
        self.instance = Some(instance.to_owned());
        self.down = None;
        self.pending_back_online = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Observation::*;

    fn secs(t0: Instant, s: u64) -> Instant {
        t0 + Duration::from_secs(s)
    }

    /// Tracker that has seen instance "a" online.
    fn running(t0: Instant) -> RestartTracker {
        let mut r = RestartTracker::default();
        assert_eq!(r.on_status(Status::Online, t0), None);
        assert_eq!(r.on_instance("a", t0), None);
        r
    }

    #[test]
    fn clean_stop_and_restart() {
        let t0 = Instant::now();
        let mut r = running(t0);
        assert_eq!(r.on_status(Status::Offline, secs(t0, 1)), Some(Stopped));
        assert_eq!(r.on_status(Status::Online, secs(t0, 2)), None);
        assert_eq!(r.on_instance("b", secs(t0, 2)), Some(Restarted));
    }

    #[test]
    fn crash_with_lost_seen() {
        let t0 = Instant::now();
        let mut r = running(t0);
        assert_eq!(r.on_status(Status::Lost, secs(t0, 1)), Some(ConnectionLost));
        assert_eq!(r.on_status(Status::Online, secs(t0, 5)), None);
        assert_eq!(r.on_instance("b", secs(t0, 5)), Some(Crashed));
    }

    #[test]
    fn fast_restart_that_overwrote_lost_is_a_crash() {
        let t0 = Instant::now();
        let mut r = running(t0);
        // The receiver only sees the new instance; status stayed `online`.
        assert_eq!(r.on_status(Status::Online, secs(t0, 1)), None);
        assert_eq!(r.on_instance("b", secs(t0, 1)), Some(Crashed));
    }

    #[test]
    fn lost_then_online_same_instance() {
        let t0 = Instant::now();
        let mut r = running(t0);
        assert_eq!(
            r.on_status(Status::Lost, secs(t0, 10)),
            Some(ConnectionLost)
        );
        assert_eq!(r.on_status(Status::Online, secs(t0, 41)), None);
        assert_eq!(
            r.on_instance("a", secs(t0, 41)),
            Some(BackOnline {
                outage: Duration::from_secs(31)
            })
        );
        // Repeated instance messages report nothing more.
        assert_eq!(r.on_instance("a", secs(t0, 50)), None);
    }

    #[test]
    fn clean_stop_after_lost_counts_as_clean() {
        let t0 = Instant::now();
        let mut r = running(t0);
        r.on_status(Status::Lost, secs(t0, 1));
        r.on_status(Status::Offline, secs(t0, 2));
        r.on_status(Status::Online, secs(t0, 3));
        assert_eq!(r.on_instance("b", secs(t0, 3)), Some(Restarted));
    }

    #[test]
    fn first_observations_report_nothing() {
        let t0 = Instant::now();
        let mut r = RestartTracker::default();
        assert_eq!(r.on_status(Status::Lost, t0), None);
        assert_eq!(r.on_instance("a", t0), None);
        // The next online with the same instance is a reconnection.
        r.on_status(Status::Online, secs(t0, 3));
        assert_eq!(
            r.on_instance("a", secs(t0, 3)),
            Some(BackOnline {
                outage: Duration::from_secs(3)
            })
        );
    }

    #[test]
    fn repeated_status_reports_once() {
        let t0 = Instant::now();
        let mut r = running(t0);
        assert_eq!(r.on_status(Status::Lost, t0), Some(ConnectionLost));
        assert_eq!(r.on_status(Status::Lost, t0), None);
    }
}
