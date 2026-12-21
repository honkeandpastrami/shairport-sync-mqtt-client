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
mod tests;
