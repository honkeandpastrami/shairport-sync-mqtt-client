//! Service configuration: TOML file with a default for every key.
//!
//! Unknown keys are rejected so that typos fail at startup instead of being
//! silently ignored.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Default location of the configuration file, as installed by the package.
pub const DEFAULT_PATH: &str = "/etc/shairport-sync-mqtt-client/config.toml";

/// Default HTTP port, picked to stay clear of other services' defaults.
pub const DEFAULT_PORT: u16 = 8497;

/// Name of the systemd credential holding the MQTT password
/// (`LoadCredential=mqtt-password:...`).
pub const PASSWORD_CREDENTIAL: &str = "mqtt-password";

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub broker: Broker,
    pub player: Player,
    pub republish: Republish,
    pub web: Web,
    pub history: History,
    pub events: Events,
    pub health: Health,
}

/// The MQTT broker (e.g. Mosquitto) this service connects to: the same one
/// Shairport Sync publishes to.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Broker {
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    /// Read once at startup. Ignored when the systemd credential
    /// [`PASSWORD_CREDENTIAL`] is present.
    pub password_file: Option<PathBuf>,
    /// This service's MQTT client id, which names its session at the broker.
    /// Fixed, with clean session off, so the broker queues messages for it
    /// while the service is away (MQTT-RECEIVER.md §5.4). Not a topic.
    pub client_id: String,
}

impl Default for Broker {
    fn default() -> Self {
        Self {
            host: "localhost".into(),
            port: 1883,
            username: None,
            password_file: None,
            client_id: "shairport-sync-mqtt-client".into(),
        }
    }
}

/// The Shairport Sync player this service follows.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Player {
    /// Display name of the player.
    pub name: String,
    /// Shairport Sync's `mqtt.topic`: the service subscribes to `<topic>/#`
    /// and sends commands to `<topic>/remote`.
    pub topic: String,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            name: "Shairport Sync".into(),
            topic: "shairport".into(),
        }
    }
}

/// This service's own state, published for home automation.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Republish {
    /// Prefix of `<topic>/state`, `<topic>/health` and `<topic>/playing`.
    pub topic: String,
}

impl Default for Republish {
    fn default() -> Self {
        Self {
            topic: "shairport-sync-mqtt-client".into(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Web {
    pub listen: SocketAddr,
    /// URL prefix the page is served under, e.g. behind a reverse proxy.
    /// Empty, or starting with `/` and without a trailing `/`.
    pub base_path: String,
}

impl Default for Web {
    fn default() -> Self {
        Self {
            listen: SocketAddr::from(([127, 0, 0, 1], DEFAULT_PORT)),
            base_path: "/airplay".into(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct History {
    pub window_secs: u64,
}

impl Default for History {
    fn default() -> Self {
        Self { window_secs: 600 }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Events {
    pub path: PathBuf,
    /// Events kept on disk; trimmed at startup and when twice this is reached.
    pub keep: usize,
    /// Events shown on the page.
    pub show: usize,
}

impl Default for Events {
    fn default() -> Self {
        Self {
            path: "/var/lib/shairport-sync-mqtt-client/events.jsonl".into(),
            keep: 500,
            show: 8,
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Health {
    pub min_dac_queue_ms_warn: f64,
    /// Compared with the absolute value of the window's average sync error.
    pub sync_error_ms_warn: f64,
}

impl Default for Health {
    fn default() -> Self {
        Self {
            min_dac_queue_ms_warn: 20.0,
            sync_error_ms_warn: 5.0,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("cannot read {path}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("invalid configuration in {path}")]
    Parse {
        path: PathBuf,
        source: Box<toml::de::Error>,
    },
    #[error("invalid configuration: {0}")]
    Invalid(String),
}

impl Config {
    /// Loads and validates the file at `path`.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.to_owned(),
            source,
        })?;
        Self::parse(&text).map_err(|e| match e {
            ConfigError::Parse { source, .. } => ConfigError::Parse {
                path: path.to_owned(),
                source,
            },
            other => other,
        })
    }

    /// Parses and validates TOML text.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let config: Config = toml::from_str(text).map_err(|source| {
            if let Some(msg) = old_layout(text) {
                return ConfigError::Invalid(msg);
            }
            ConfigError::Parse {
                path: PathBuf::new(),
                source: Box::new(source),
            }
        })?;
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<(), ConfigError> {
        let invalid = |msg: String| Err(ConfigError::Invalid(msg));
        let b = &self.broker;

        if b.host.is_empty() {
            return invalid("broker.host must not be empty".into());
        }
        if b.client_id.is_empty() {
            return invalid("broker.client_id must not be empty".into());
        }
        if b.password_file.is_some() && b.username.is_none() {
            return invalid("broker.password_file requires broker.username".into());
        }
        let (player, republish) = (&self.player.topic, &self.republish.topic);
        for (key, topic) in [("player.topic", player), ("republish.topic", republish)] {
            if !is_plain_topic(topic) {
                return invalid(format!(
                    "{key} must be a non-empty topic without wildcards or leading/trailing '/'"
                ));
            }
        }
        if republish == player || republish.starts_with(&format!("{player}/")) {
            return invalid(
                "republish.topic must not be inside player.topic: the service subscribes to \
                 <player.topic>/# and would receive its own messages"
                    .into(),
            );
        }

        let bp = &self.web.base_path;
        if !bp.is_empty() && (!bp.starts_with('/') || bp.ends_with('/')) {
            return invalid(
                "web.base_path must be empty or start with '/' and not end with '/'".into(),
            );
        }

        if self.history.window_secs == 0 {
            return invalid("history.window_secs must be greater than 0".into());
        }
        if self.events.show == 0 || self.events.keep < self.events.show {
            return invalid("events.show must be at least 1 and not exceed events.keep".into());
        }

        let h = &self.health;
        if !(h.min_dac_queue_ms_warn.is_finite() && h.min_dac_queue_ms_warn >= 0.0) {
            return invalid("health.min_dac_queue_ms_warn must be a number >= 0".into());
        }
        if !(h.sync_error_ms_warn.is_finite() && h.sync_error_ms_warn > 0.0) {
            return invalid("health.sync_error_ms_warn must be a number > 0".into());
        }
        Ok(())
    }
}

/// Explains how to update a file written for 0.1, whose `[mqtt]` section and
/// `player.stats_interval` were replaced.
fn old_layout(text: &str) -> Option<String> {
    let table: toml::Table = toml::from_str(text).ok()?;
    let old_stats_interval = table
        .get("player")
        .and_then(|p| p.as_table())
        .is_some_and(|p| p.contains_key("stats_interval"));
    (table.contains_key("mqtt") || old_stats_interval).then(|| {
        "this file uses the 0.1 layout: move [mqtt] host, port, username, password_file and \
         client_id to [broker], mqtt.topic to player.topic and mqtt.monitor_topic to \
         republish.topic, and delete player.stats_interval (Shairport Sync now publishes it)"
            .to_string()
    })
}

fn is_plain_topic(topic: &str) -> bool {
    !topic.is_empty()
        && !topic.starts_with('/')
        && !topic.ends_with('/')
        && !topic.contains(['#', '+', '\0'])
}

#[cfg(test)]
mod tests;
