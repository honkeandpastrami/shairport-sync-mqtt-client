//! Republishes the monitor's verdict as retained MQTT messages:
//!
//! - `<republish.topic>/state`: `unknown` | `down` | `stopped` | `stalled` | `playing` | `idle`
//! - `<republish.topic>/health`: `clean` | `degraded` | `faulty` | `none`
//! - `<republish.topic>/playing`: `1` | `0`, mirrored from state
//!
//! Each value is published when it changes and again after every reconnect,
//! since the last will may have replaced `state` meanwhile. On shutdown the
//! state becomes `unknown`, the same value the last will carries.

use std::sync::Arc;
use std::time::Duration;

use rumqttc::{AsyncClient, QoS};
use tokio::sync::watch;

use crate::engine::state::PlayerState;
use crate::snapshot::Snapshot;

/// The value published on shutdown and as the last will.
pub const GONE: &str = "unknown";

/// How long to wait after connecting before the first publish, so the
/// player's retained messages are in and `unknown` does not flash by.
const SETTLE: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Values {
    state: &'static str,
    health: &'static str,
    playing: &'static str,
}

impl Values {
    fn of(s: &Snapshot) -> Self {
        Self {
            state: s.state.as_str(),
            health: s.health.as_ref().map_or("none", |h| h.level.as_str()),
            playing: if s.state == PlayerState::Playing {
                "1"
            } else {
                "0"
            },
        }
    }
}

/// The retained topics, and what was last published to them on the current
/// connection.
pub struct Republisher {
    state: String,
    health: String,
    playing: String,
    published: Option<Values>,
}

impl Republisher {
    pub fn new(topic: &str) -> Self {
        Self {
            state: format!("{topic}/state"),
            health: format!("{topic}/health"),
            playing: format!("{topic}/playing"),
            published: None,
        }
    }

    /// The messages to publish for this snapshot: those that changed, or all
    /// of them on a new connection. Nothing while the broker is unreachable.
    pub fn next(&mut self, s: &Snapshot) -> Vec<(&str, &'static str)> {
        if !s.broker_connected {
            self.published = None;
            return Vec::new();
        }
        let new = Values::of(s);
        let old = self.published.replace(new);
        let changed = |f: fn(&Values) -> &'static str| old.is_none_or(|o| f(&o) != f(&new));
        let mut out = Vec::new();
        if changed(|v| v.state) {
            out.push((self.state.as_str(), new.state));
        }
        if changed(|v| v.health) {
            out.push((self.health.as_str(), new.health));
        }
        if changed(|v| v.playing) {
            out.push((self.playing.as_str(), new.playing));
        }
        out
    }

    /// Whether this snapshot starts a new connection.
    fn connecting(&self, s: &Snapshot) -> bool {
        s.broker_connected && self.published.is_none()
    }

    /// The message to publish before a clean disconnect, if connected.
    pub fn farewell(&self) -> Option<(&str, &'static str)> {
        self.published.map(|_| (self.state.as_str(), GONE))
    }
}

/// Follows the snapshots until `stop` resolves, then publishes the farewell.
/// The MQTT link must disconnect only after this returns, so the farewell is
/// sent ahead of the DISCONNECT.
pub async fn run(
    client: AsyncClient,
    mut republisher: Republisher,
    mut snapshots: watch::Receiver<Arc<Snapshot>>,
    stop: impl std::future::Future<Output = ()>,
) {
    tokio::pin!(stop);
    loop {
        if republisher.connecting(&snapshots.borrow()) {
            tokio::select! {
                () = tokio::time::sleep(SETTLE) => {}
                () = &mut stop => break,
            }
        }
        let snapshot = snapshots.borrow_and_update().clone();
        for (topic, value) in republisher.next(&snapshot) {
            publish(&client, topic, value).await;
        }
        tokio::select! {
            changed = snapshots.changed() => if changed.is_err() { break },
            () = &mut stop => break,
        }
    }
    if let Some((topic, value)) = republisher.farewell() {
        publish(&client, topic, value).await;
    }
}

async fn publish(client: &AsyncClient, topic: &str, value: &'static str) {
    tracing::debug!("republish {topic} = {value}");
    if let Err(e) = client.publish(topic, QoS::AtLeastOnce, true, value).await {
        tracing::error!("cannot publish {value} to {topic}: {e}");
    }
}

#[cfg(test)]
mod tests;
