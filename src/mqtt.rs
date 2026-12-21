//! MQTT connection to the broker.
//!
//! Connection settings follow MQTT-RECEIVER.md §5.4: fixed client id, clean
//! session off, QoS 1 subscription to `<topic>/#`. The last will marks this
//! service's republished state as `unknown` if it dies.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use rumqttc::{AsyncClient, Event, EventLoop, LastWill, MqttOptions, Outgoing, Packet, QoS};
use tokio::sync::mpsc;

use crate::config::{self, Config};

/// How quickly the broker notices this service is gone and publishes its will.
const KEEP_ALIVE: Duration = Duration::from_secs(20);
/// Cover art arrives as one binary message; allow it to be large.
const MAX_INCOMING_PACKET: usize = 8 * 1024 * 1024;
const MAX_OUTGOING_PACKET: usize = 64 * 1024;
const RECONNECT_MIN: Duration = Duration::from_secs(1);
const RECONNECT_MAX: Duration = Duration::from_secs(30);

/// What the connection reports to the rest of the service.
#[derive(Debug, Clone, PartialEq)]
pub enum LinkEvent {
    Connected,
    Disconnected,
    Publish {
        topic: String,
        payload: bytes::Bytes,
        /// Set on retained messages delivered on subscribing.
        retain: bool,
    },
}

/// Topics derived from the configuration.
#[derive(Debug, Clone)]
pub struct Topics {
    /// `<topic>/#`
    pub subscribe: String,
    /// `<republish.topic>/state`
    pub monitor_state: String,
}

impl Topics {
    pub fn new(config: &Config) -> Self {
        Self {
            subscribe: format!("{}/#", config.player.topic),
            monitor_state: format!("{}/state", config.republish.topic),
        }
    }
}

/// Builds the client options. `password` comes from [`resolve_password`].
pub fn options(config: &Config, password: Option<String>) -> MqttOptions {
    let m = &config.broker;
    let topics = Topics::new(config);
    let mut opts = MqttOptions::new(&m.client_id, &m.host, m.port);
    opts.set_clean_session(false)
        .set_keep_alive(KEEP_ALIVE)
        .set_max_packet_size(MAX_INCOMING_PACKET, MAX_OUTGOING_PACKET)
        .set_last_will(LastWill::new(
            topics.monitor_state,
            crate::republish::GONE,
            QoS::AtLeastOnce,
            true,
        ));
    if let Some(user) = &m.username {
        opts.set_credentials(user, password.unwrap_or_default());
    }
    opts
}

/// Finds the MQTT password: the systemd credential if present, else
/// `broker.password_file`. Trailing newlines are removed.
pub fn resolve_password(
    mqtt: &config::Broker,
    credentials_dir: Option<&Path>,
) -> Result<Option<String>> {
    let credential = credentials_dir
        .map(|dir| dir.join(config::PASSWORD_CREDENTIAL))
        .filter(|path| path.exists());
    let path: PathBuf = match (credential, &mqtt.password_file) {
        (Some(path), _) => path,
        (None, Some(path)) => path.clone(),
        (None, None) => return Ok(None),
    };
    if mqtt.username.is_none() {
        bail!(
            "an MQTT password was found in {} but broker.username is not set",
            path.display()
        );
    }
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("cannot read MQTT password from {}", path.display()))?;
    Ok(Some(text.trim_end_matches(['\r', '\n']).to_owned()))
}

/// Drives the event loop until `shutdown` resolves, forwarding link events.
/// Reconnects with exponential backoff; subscribes on every connection.
pub async fn run<T: From<LinkEvent>>(
    client: AsyncClient,
    mut eventloop: EventLoop,
    topics: Topics,
    events: mpsc::Sender<T>,
    shutdown: impl std::future::Future<Output = ()>,
) {
    tokio::pin!(shutdown);
    let mut backoff = RECONNECT_MIN;
    let mut connected = false;
    loop {
        let polled = tokio::select! {
            polled = eventloop.poll() => polled,
            () = &mut shutdown => break,
        };
        match polled {
            Ok(Event::Incoming(Packet::ConnAck(ack))) => {
                tracing::info!(
                    session_present = ack.session_present,
                    "connected to MQTT broker"
                );
                backoff = RECONNECT_MIN;
                connected = true;
                if let Err(e) = client.subscribe(&topics.subscribe, QoS::AtLeastOnce).await {
                    tracing::error!("cannot queue subscription to {}: {e}", topics.subscribe);
                }
                send(&events, LinkEvent::Connected).await;
            }
            Ok(Event::Incoming(Packet::Publish(p))) => {
                send(
                    &events,
                    LinkEvent::Publish {
                        topic: p.topic,
                        payload: p.payload,
                        retain: p.retain,
                    },
                )
                .await;
            }
            Ok(Event::Incoming(Packet::SubAck(ack))) => {
                tracing::debug!(?ack.return_codes, "subscribed to {}", topics.subscribe);
            }
            Ok(_) => {}
            Err(e) => {
                if connected {
                    connected = false;
                    send(&events, LinkEvent::Disconnected).await;
                }
                tracing::warn!(
                    "MQTT connection error: {e}; retrying in {}s",
                    backoff.as_secs()
                );
                tokio::select! {
                    () = tokio::time::sleep(backoff) => {}
                    () = &mut shutdown => break,
                }
                backoff = (backoff * 2).min(RECONNECT_MAX);
            }
        }
    }
    if connected {
        disconnect(&client, &mut eventloop).await;
    }
}

/// Sends a clean DISCONNECT, so the broker does not publish the last will.
async fn disconnect(client: &AsyncClient, eventloop: &mut EventLoop) {
    if client.disconnect().await.is_err() {
        return;
    }
    let flushed = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match eventloop.poll().await {
                Ok(Event::Outgoing(Outgoing::Disconnect)) | Err(_) => break,
                Ok(_) => {}
            }
        }
    });
    if flushed.await.is_err() {
        tracing::warn!("timed out sending MQTT disconnect");
    } else {
        tracing::info!("disconnected from MQTT broker");
    }
}

async fn send<T: From<LinkEvent>>(events: &mpsc::Sender<T>, event: LinkEvent) {
    if events.send(event.into()).await.is_err() {
        tracing::debug!("link event receiver closed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mqtt(username: Option<&str>, password_file: Option<&Path>) -> config::Broker {
        config::Broker {
            username: username.map(Into::into),
            password_file: password_file.map(Into::into),
            ..config::Broker::default()
        }
    }

    #[test]
    fn options_follow_receiver_contract() {
        let config = Config::default();
        let opts = options(&config, None);
        assert_eq!(opts.client_id(), "shairport-sync-mqtt-client");
        assert!(!opts.clean_session());
        assert_eq!(opts.keep_alive(), KEEP_ALIVE);
        let will = opts.last_will().unwrap();
        assert_eq!(will.topic, "shairport-sync-mqtt-client/state");
        assert_eq!(&will.message[..], b"unknown");
        assert_eq!(will.qos, QoS::AtLeastOnce);
        assert!(will.retain);
        assert!(opts.credentials().is_none());
    }

    #[test]
    fn topics_are_derived_from_config() {
        let t = Topics::new(&Config::default());
        assert_eq!(t.subscribe, "shairport/#");
        assert_eq!(t.monitor_state, "shairport-sync-mqtt-client/state");
    }

    #[test]
    fn no_password_configured() {
        assert_eq!(resolve_password(&mqtt(None, None), None).unwrap(), None);
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            resolve_password(&mqtt(None, None), Some(dir.path())).unwrap(),
            None
        );
    }

    #[test]
    fn password_file_is_read_and_trimmed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pw");
        std::fs::write(&file, "s3cret\n").unwrap();
        let pw = resolve_password(&mqtt(Some("u"), Some(&file)), None).unwrap();
        assert_eq!(pw.as_deref(), Some("s3cret"));
    }

    #[test]
    fn credential_takes_precedence() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pw");
        std::fs::write(&file, "from-file").unwrap();
        let creds = dir.path().join("creds");
        std::fs::create_dir(&creds).unwrap();
        std::fs::write(creds.join(config::PASSWORD_CREDENTIAL), "from-cred\n").unwrap();
        let pw = resolve_password(&mqtt(Some("u"), Some(&file)), Some(&creds)).unwrap();
        assert_eq!(pw.as_deref(), Some("from-cred"));
    }

    #[test]
    fn credential_without_username_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(config::PASSWORD_CREDENTIAL), "x").unwrap();
        let err = resolve_password(&mqtt(None, None), Some(dir.path())).unwrap_err();
        assert!(err.to_string().contains("broker.username"));
    }

    #[test]
    fn missing_password_file_is_an_error_without_leaking() {
        let err = resolve_password(&mqtt(Some("u"), Some(Path::new("/nonexistent/pw"))), None)
            .unwrap_err();
        assert!(err.to_string().contains("/nonexistent/pw"));
    }
}
