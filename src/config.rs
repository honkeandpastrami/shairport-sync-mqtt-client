//! Service configuration: TOML file with a default for every key.
//!
//! Unknown keys are rejected so that typos fail at startup instead of being
//! silently ignored.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Default location of the configuration file, as installed by the package.
pub const DEFAULT_PATH: &str = "/etc/shairport-sync-mqtt-client/config.toml";

/// Name of the systemd credential holding the MQTT password
/// (`LoadCredential=mqtt-password:...`).
pub const PASSWORD_CREDENTIAL: &str = "mqtt-password";

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub mqtt: Mqtt,
    pub player: Player,
    pub web: Web,
    pub history: History,
    pub events: Events,
    pub health: Health,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Mqtt {
    pub host: String,
    pub port: u16,
    /// Fixed client id; with clean session off the broker queues messages
    /// for it while the service is away (MQTT-RECEIVER.md §5.4).
    pub client_id: String,
    pub username: Option<String>,
    /// Read once at startup. Ignored when the systemd credential
    /// [`PASSWORD_CREDENTIAL`] is present.
    pub password_file: Option<PathBuf>,
    /// Shairport Sync's `mqtt.topic`.
    pub topic: String,
    /// Where this service republishes its state for home automation.
    pub monitor_topic: String,
}

impl Default for Mqtt {
    fn default() -> Self {
        Self {
            host: "localhost".into(),
            port: 1883,
            client_id: "shairport-sync-mqtt-client".into(),
            username: None,
            password_file: None,
            topic: "shairport".into(),
            monitor_topic: "shairport-sync-mqtt-client".into(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Player {
    /// Display name of the player.
    pub name: String,
    /// Shairport Sync's `mqtt.stats_interval`, seconds; `0` means statistics
    /// are off. Needed by the STALLED rule until `instance` carries it.
    pub stats_interval: f64,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            name: "Shairport Sync".into(),
            stats_interval: 2.0,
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
            listen: SocketAddr::from(([127, 0, 0, 1], 8088)),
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
        let config: Config = toml::from_str(text).map_err(|source| ConfigError::Parse {
            path: PathBuf::new(),
            source: Box::new(source),
        })?;
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<(), ConfigError> {
        let invalid = |msg: String| Err(ConfigError::Invalid(msg));
        let m = &self.mqtt;

        if m.host.is_empty() {
            return invalid("mqtt.host must not be empty".into());
        }
        if m.client_id.is_empty() {
            return invalid("mqtt.client_id must not be empty".into());
        }
        if m.password_file.is_some() && m.username.is_none() {
            return invalid("mqtt.password_file requires mqtt.username".into());
        }
        for (key, topic) in [
            ("mqtt.topic", &m.topic),
            ("mqtt.monitor_topic", &m.monitor_topic),
        ] {
            if !is_plain_topic(topic) {
                return invalid(format!(
                    "{key} must be a non-empty topic without wildcards or leading/trailing '/'"
                ));
            }
        }
        if m.monitor_topic == m.topic || m.monitor_topic.starts_with(&format!("{}/", m.topic)) {
            return invalid(
                "mqtt.monitor_topic must not be inside mqtt.topic: the service subscribes to \
                 <topic>/# and would receive its own messages"
                    .into(),
            );
        }

        let si = self.player.stats_interval;
        if !(si == 0.0 || (0.5..=60.0).contains(&si)) {
            return invalid("player.stats_interval must be 0 (off) or between 0.5 and 60".into());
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

fn is_plain_topic(topic: &str) -> bool {
    !topic.is_empty()
        && !topic.starts_with('/')
        && !topic.ends_with('/')
        && !topic.contains(['#', '+', '\0'])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invalid(text: &str) -> String {
        match Config::parse(text) {
            Err(ConfigError::Invalid(msg)) => msg,
            other => panic!("expected Invalid, got {other:?}"),
        }
    }

    #[test]
    fn empty_file_gives_defaults() {
        assert_eq!(Config::parse("").unwrap(), Config::default());
    }

    #[test]
    fn packaged_config_parses_to_defaults() {
        let text = include_str!("../packaging/config.toml");
        assert_eq!(Config::parse(text).unwrap(), Config::default());
    }

    #[test]
    fn overrides_apply() {
        let c = Config::parse(
            r#"
            [mqtt]
            host = "broker.example"
            username = "monitor"
            password_file = "/run/secret"
            [player]
            stats_interval = 0
            [web]
            listen = "0.0.0.0:9000"
            base_path = ""
            "#,
        )
        .unwrap();
        assert_eq!(c.mqtt.host, "broker.example");
        assert_eq!(
            c.mqtt.password_file.as_deref(),
            Some(Path::new("/run/secret"))
        );
        assert_eq!(c.player.stats_interval, 0.0);
        assert_eq!(c.web.listen.port(), 9000);
        assert_eq!(c.web.base_path, "");
    }

    #[test]
    fn unknown_key_is_rejected() {
        assert!(matches!(
            Config::parse("[mqtt]\nhots = \"x\""),
            Err(ConfigError::Parse { .. })
        ));
    }

    #[test]
    fn wrong_type_is_rejected() {
        assert!(matches!(
            Config::parse("[mqtt]\nport = \"x\""),
            Err(ConfigError::Parse { .. })
        ));
    }

    #[test]
    fn invalid_values_are_rejected() {
        assert!(invalid("[mqtt]\ntopic = \"a/#\"").contains("mqtt.topic"));
        assert!(invalid("[mqtt]\nmonitor_topic = \"shairport/mon\"").contains("inside"));
        assert!(invalid("[mqtt]\nmonitor_topic = \"shairport\"").contains("inside"));
        assert!(invalid("[mqtt]\npassword_file = \"/x\"").contains("username"));
        assert!(invalid("[player]\nstats_interval = 0.2").contains("stats_interval"));
        assert!(invalid("[web]\nbase_path = \"airplay\"").contains("base_path"));
        assert!(invalid("[web]\nbase_path = \"/airplay/\"").contains("base_path"));
        assert!(invalid("[history]\nwindow_secs = 0").contains("window_secs"));
        assert!(invalid("[events]\nshow = 10\nkeep = 5").contains("events.show"));
        assert!(invalid("[health]\nsync_error_ms_warn = 0").contains("sync_error"));
    }

    #[test]
    fn monitor_topic_sharing_a_prefix_is_fine() {
        Config::parse("[mqtt]\nmonitor_topic = \"shairport-monitor\"").unwrap();
    }

    #[test]
    fn load_reports_path() {
        let err = Config::load(Path::new("/nonexistent/config.toml")).unwrap_err();
        assert!(err.to_string().contains("/nonexistent/config.toml"));

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "[mqtt]\nport = \"x\"").unwrap();
        let err = Config::load(&path).unwrap_err();
        assert!(err.to_string().contains(path.to_str().unwrap()));
    }
}
