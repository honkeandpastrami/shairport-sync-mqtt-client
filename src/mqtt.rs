//! MQTT connection to the broker.
//!
//! Subscribes to `<topic>/#`. The session is clean: Shairport Sync publishes at
//! QoS 0, which brokers don't queue, and its retained topics give the present
//! state on every connection. The last will marks this service's republished
//! state as `unknown` if it dies.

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
    opts.set_clean_session(true)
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
mod tests;
