//! The `serve` command: the long-running service.

use anyhow::{Context, Result};
use rumqttc::AsyncClient;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::mpsc;

use crate::cli::ServeArgs;
use crate::config::Config;
use crate::mqtt::{self, LinkEvent, Topics};

const LINK_CHANNEL_CAPACITY: usize = 64;
const MQTT_REQUEST_CAPACITY: usize = 16;

pub fn run(args: &ServeArgs) -> Result<()> {
    let config = Config::load(&args.config)?;
    let credentials_dir = std::env::var_os("CREDENTIALS_DIRECTORY").map(std::path::PathBuf::from);
    let password = mqtt::resolve_password(&config.mqtt, credentials_dir.as_deref())?;

    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?
        .block_on(serve(config, password))
}

async fn serve(config: Config, password: Option<String>) -> Result<()> {
    let mut terminate = signal(SignalKind::terminate()).context("cannot handle SIGTERM")?;
    let mut interrupt = signal(SignalKind::interrupt()).context("cannot handle SIGINT")?;
    let shutdown = async move {
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
        }
        tracing::info!("shutting down");
    };

    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        broker = %format!("{}:{}", config.mqtt.host, config.mqtt.port),
        topic = %config.mqtt.topic,
        "starting"
    );

    let (client, eventloop) =
        AsyncClient::new(mqtt::options(&config, password), MQTT_REQUEST_CAPACITY);
    let (tx, mut rx) = mpsc::channel(LINK_CHANNEL_CAPACITY);
    let link = tokio::spawn(mqtt::run(
        client,
        eventloop,
        Topics::new(&config.mqtt),
        tx,
        shutdown,
    ));

    // The engine consumes these from milestone 2 on; for now, log them.
    while let Some(event) = rx.recv().await {
        match event {
            LinkEvent::Connected => tracing::debug!("link up"),
            LinkEvent::Disconnected => tracing::debug!("link down"),
            LinkEvent::Publish { topic, payload } => {
                tracing::debug!(%topic, bytes = payload.len(), "message");
            }
        }
    }
    link.await.context("MQTT task failed")?;
    Ok(())
}
