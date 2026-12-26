//! Which of two Shairport Sync builds is publishing.
//!
//! - [`Dialect::Counters`] (docs/MQTT-RECEIVER.md) publishes `instance` right
//!   after `online`, and raw counters in `stats`.
//! - [`Dialect::Summary`] (docs/MQTT-SUMMARY.md) has no `instance`, and
//!   publishes ready-made figures in `player_statistics`.
//!
//! One may replace the other at any time, and the broker keeps the retained
//! topics of the one that left. So only live messages settle the question.
//! Retained ones give a first guess, or none when both kinds are there.

use std::time::{Duration, Instant};

/// How long after `online` an `instance` can still come. They are sent
/// together.
const INSTANCE_GRACE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    Counters,
    Summary,
}

impl Dialect {
    pub fn describe(self) -> &'static str {
        match self {
            Self::Counters => "counters (MQTT-RECEIVER.md)",
            Self::Summary => "summary statistics (MQTT-SUMMARY.md)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub to: Dialect,
    /// The other dialect was known to run before, not just guessed.
    pub replaced: bool,
}

#[derive(Debug, Default)]
pub struct DialectTracker {
    current: Option<Dialect>,
    /// `current` comes from live evidence.
    settled: bool,
    /// Latest instance id seen, retained or not.
    instance: Option<String>,
    retained_summary: bool,
    /// An `online` that no `instance` has followed yet.
    unconfirmed: Option<Instant>,
    /// A credible `instance` arrived on this broker connection. Retained
    /// messages come in any order, so it may precede its `online`.
    confirmed: bool,
}

impl DialectTracker {
    pub fn current(&self) -> Option<Dialect> {
        self.current
    }

    /// `Counters`, and the player online now has shown it. What is known of
    /// `instance`, clock and device otherwise belongs to a previous process.
    pub fn is_counters(&self) -> bool {
        self.current == Some(Dialect::Counters) && !self.is_unconfirmed()
    }

    pub fn is_unconfirmed(&self) -> bool {
        self.unconfirmed.is_some()
    }

    pub fn connected(&mut self) {
        self.confirmed = false;
        self.unconfirmed = None;
    }

    pub fn disconnected(&mut self) {
        self.unconfirmed = None;
    }

    pub fn online(&mut self, retain: bool, now: Instant) {
        if !retain {
            self.confirmed = false;
        }
        self.unconfirmed = (!self.confirmed).then_some(now);
    }

    /// `offline` arrived. `Some` when it ends an unconfirmed `online`, which
    /// makes it a `Summary` player's.
    pub fn offline(&mut self) -> Option<Option<Change>> {
        self.unconfirmed?;
        Some(self.settle(Dialect::Summary))
    }

    /// `Some` when the wait for an `instance` is over.
    pub fn tick(&mut self, now: Instant) -> Option<Option<Change>> {
        let since = self.unconfirmed?;
        (now.saturating_duration_since(since) >= INSTANCE_GRACE)
            .then(|| self.settle(Dialect::Summary))
    }

    /// A live `instance`.
    pub fn instance(&mut self, id: &str) -> Option<Change> {
        self.instance = Some(id.to_owned());
        self.counters()
    }

    /// Evidence that only a `Counters` player gives.
    pub fn counters(&mut self) -> Option<Change> {
        self.confirmed = true;
        self.settle(Dialect::Counters)
    }

    /// A retained `instance`. `None` when it is left over from a player that
    /// no longer runs. `stopped`: the instance known so far stopped for good.
    pub fn retained_instance(&mut self, id: &str, stopped: bool) -> Option<Option<Change>> {
        let known = self.instance.as_deref() == Some(id);
        let replaced = self.settled && self.current == Some(Dialect::Summary);
        if known && (stopped || replaced) {
            return None;
        }
        self.instance = Some(id.to_owned());
        self.confirmed = true;
        self.unconfirmed = None;
        if self.settled {
            return Some(self.settle(Dialect::Counters));
        }
        self.current = (!self.retained_summary).then_some(Dialect::Counters);
        Some(None)
    }

    /// Live `player_statistics`. Also returns whether it confirmed an
    /// `online`.
    pub fn summary(&mut self) -> (Option<Change>, bool) {
        let unconfirmed = self.unconfirmed.is_some();
        (self.settle(Dialect::Summary), unconfirmed)
    }

    pub fn retained_summary(&mut self) {
        self.retained_summary = true;
        if !self.settled {
            self.current = self.instance.is_none().then_some(Dialect::Summary);
        }
    }

    fn settle(&mut self, to: Dialect) -> Option<Change> {
        self.unconfirmed = None;
        let replaced = self.settled;
        self.settled = true;
        (self.current.replace(to) != Some(to)).then_some(Change { to, replaced })
    }
}

#[cfg(test)]
mod tests;
