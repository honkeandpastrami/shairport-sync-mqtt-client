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
    /// Same instance came back after `lost`. Without instances (`Summary`),
    /// the player came back, restarted or not.
    BackOnline {
        outage: Duration,
    },
    /// New instance after a clean stop.
    Restarted,
    /// A different build of the player took over from one that doesn't say how
    /// it stopped.
    Replaced,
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
    pending_back_online: Option<Duration>,
}

impl RestartTracker {
    /// The first status seen after this service starts is the current
    /// state, not a change, and reports nothing. `offline_is_clean`: the
    /// player says `offline` only for a clean stop.
    pub fn on_status(
        &mut self,
        status: Status,
        offline_is_clean: bool,
        now: Instant,
    ) -> Option<Observation> {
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
            Status::Offline if !offline_is_clean => {
                self.down = Some(Status::Offline);
                self.lost_at = Some(now);
                previous.map(|_| Observation::ConnectionLost)
            }
            Status::Offline => {
                self.down = Some(Status::Offline);
                self.lost_at = None;
                previous.map(|_| Observation::Stopped)
            }
            Status::Online => {
                self.pending_back_online = self
                    .lost_at
                    .take()
                    .map(|lost_at| now.saturating_duration_since(lost_at));
                None
            }
        }
    }

    /// The first instance seen after this service starts reports nothing.
    pub fn on_instance(&mut self, instance: &str) -> Option<Observation> {
        let Some(known) = &self.instance else {
            let down = self.down.filter(|_| self.status != Some(Status::Online));
            self.record(instance);
            // It is how this instance ended, when both are retained.
            self.down = down;
            return None;
        };
        if known == instance {
            return self.back_online();
        }
        let observation = self.new_process();
        self.record(instance);
        Some(observation)
    }

    /// An `online` after an outage, when no `instance` will tell more.
    pub fn back_online(&mut self) -> Option<Observation> {
        self.pending_back_online
            .take()
            .map(|outage| Observation::BackOnline { outage })
    }

    /// What it means that a new process runs.
    pub fn new_process(&self) -> Observation {
        if self.stopped() {
            Observation::Restarted
        } else {
            Observation::Crashed
        }
    }

    /// `offline` was the last end seen of the current instance.
    pub fn stopped(&self) -> bool {
        self.down == Some(Status::Offline)
    }

    /// Forgets the instance: another build of the player runs now.
    pub fn forget(&mut self) {
        *self = Self {
            status: self.status,
            ..Self::default()
        };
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
