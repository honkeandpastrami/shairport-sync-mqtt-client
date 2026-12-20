//! The `serve` command: the long-running service.
//!
//! MQTT link events and a 1 s tick go into one channel consumed by the
//! engine task, the sole owner of the player model. After each input the
//! engine publishes a fresh snapshot and hands new events to the writer.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use rumqttc::AsyncClient;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::{mpsc, watch};

use crate::cli::ServeArgs;
use crate::config::Config;
use crate::engine::events::Event;
use crate::engine::{Engine, Input, Now, Settings};
use crate::event_store::EventStore;
use crate::mqtt::{self, Topics};
use crate::snapshot::Snapshot;

const INPUT_CHANNEL_CAPACITY: usize = 64;
const MQTT_REQUEST_CAPACITY: usize = 16;
const TICK: Duration = Duration::from_secs(1);

pub fn run(args: &ServeArgs) -> Result<()> {
    let config = Config::load(&args.config)?;
    let credentials_dir = std::env::var_os("CREDENTIALS_DIRECTORY").map(std::path::PathBuf::from);
    let password = mqtt::resolve_password(&config.mqtt, credentials_dir.as_deref())?;
    let (store, events) = EventStore::open(&config.events.path, config.events.keep)?;

    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?
        .block_on(serve(config, password, store, events))
}

fn now() -> Now {
    Now {
        mono: Instant::now(),
        wall: SystemTime::now(),
    }
}

async fn serve(
    config: Config,
    password: Option<String>,
    store: EventStore,
    events: Vec<Event>,
) -> Result<()> {
    let (stop_tx, stop_rx) = watch::channel(false);
    let mut terminate = signal(SignalKind::terminate()).context("cannot handle SIGTERM")?;
    let mut interrupt = signal(SignalKind::interrupt()).context("cannot handle SIGINT")?;
    tokio::spawn(async move {
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
        }
        tracing::info!("shutting down");
        let _ = stop_tx.send(true);
    });
    let stopped = |mut rx: watch::Receiver<bool>| async move {
        let _ = rx.wait_for(|stop| *stop).await;
    };

    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        broker = %format!("{}:{}", config.mqtt.host, config.mqtt.port),
        topic = %config.mqtt.topic,
        "starting"
    );

    let (input_tx, input_rx) = mpsc::channel(INPUT_CHANNEL_CAPACITY);
    let (client, eventloop) =
        AsyncClient::new(mqtt::options(&config, password), MQTT_REQUEST_CAPACITY);
    let link = tokio::spawn(mqtt::run(
        client,
        eventloop,
        Topics::new(&config.mqtt),
        input_tx.clone(),
        stopped(stop_rx.clone()),
    ));
    let ticker = tokio::spawn(tick(input_tx, stopped(stop_rx)));

    let writer = spawn_event_writer(store);
    let engine = Engine::new(Settings::from(&config), events);
    // Consumers (web, republisher) subscribe to this from milestone 3 on.
    let (snapshot_tx, _) = watch::channel(Arc::new(engine.snapshot(now())));
    run_engine(engine, input_rx, &snapshot_tx, &writer).await;

    link.await.context("MQTT task failed")?;
    ticker.await.context("tick task failed")?;
    drop(writer);
    Ok(())
}

async fn tick(inputs: mpsc::Sender<Input>, stop: impl std::future::Future<Output = ()>) {
    tokio::pin!(stop);
    let mut interval = tokio::time::interval(TICK);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = interval.tick() => {
                if inputs.send(Input::Tick).await.is_err() {
                    break;
                }
            }
            () = &mut stop => break,
        }
    }
}

/// Runs until every input sender is gone.
async fn run_engine(
    mut engine: Engine,
    mut inputs: mpsc::Receiver<Input>,
    snapshots: &watch::Sender<Arc<Snapshot>>,
    writer: &std::sync::mpsc::Sender<Event>,
) {
    let mut previous = snapshots.borrow().clone();
    while let Some(input) = inputs.recv().await {
        let now = now();
        for event in engine.step(input, now) {
            tracing::info!(kind = ?event.kind, "{}: {}", event.title, event.detail);
            if writer.send(event).is_err() {
                tracing::error!("event writer stopped");
            }
        }
        let snapshot = Arc::new(engine.snapshot(now));
        if snapshot.state != previous.state {
            tracing::info!("state: {}", snapshot.state.as_str());
        }
        let level = |s: &Snapshot| s.health.as_ref().map(|h| h.level);
        if level(&snapshot) != level(&previous) {
            match &snapshot.health {
                Some(h) => tracing::info!("health: {} ({})", h.level.as_str(), h.reason),
                None => tracing::info!("health: none"),
            }
        }
        snapshots.send_replace(snapshot.clone());
        previous = snapshot;
    }
}

/// Appends events to disk on a dedicated thread, off the async runtime.
fn spawn_event_writer(mut store: EventStore) -> std::sync::mpsc::Sender<Event> {
    let (tx, rx) = std::sync::mpsc::channel::<Event>();
    std::thread::spawn(move || {
        for event in rx {
            if let Err(e) = store.append(&event) {
                tracing::error!("{e:#}");
            }
        }
    });
    tx
}
