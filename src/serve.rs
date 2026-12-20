//! The `serve` command: the long-running service.
//!
//! MQTT link events and a 1 s tick go into one channel consumed by the
//! engine task, the sole owner of the player model. After each input the
//! engine publishes a fresh snapshot and hands new events to the writer.
//! Snapshots feed the web zones and the MQTT republisher.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use jiff::tz::TimeZone;
use rumqttc::{AsyncClient, QoS};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::{broadcast, mpsc, watch};

use crate::cli::ServeArgs;
use crate::config::Config;
use crate::engine::events::Event;
use crate::engine::{Engine, Input, Now, Settings};
use crate::event_store::EventStore;
use crate::mqtt::{self, Topics};
use crate::republish::{self, Republisher};
use crate::snapshot::Snapshot;
use crate::web::view::Ctx;
use crate::web::zones::{self, ZoneCache};
use crate::web::{self, AppState, RemoteCommand};

const INPUT_CHANNEL_CAPACITY: usize = 64;
const MQTT_REQUEST_CAPACITY: usize = 16;
const TICK: Duration = Duration::from_secs(1);
const ZONE_UPDATES_CAPACITY: usize = 32;
const COMMAND_CAPACITY: usize = 8;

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

    let writer = spawn_event_writer(store);
    let engine = Engine::new(Settings::from(&config), events);
    let (snapshot_tx, snapshot_rx) = watch::channel(Arc::new(engine.snapshot(now())));

    let (input_tx, input_rx) = mpsc::channel(INPUT_CHANNEL_CAPACITY);
    let (client, eventloop) =
        AsyncClient::new(mqtt::options(&config, password), MQTT_REQUEST_CAPACITY);
    let republisher = tokio::spawn(republish::run(
        client.clone(),
        Republisher::new(&config.mqtt.monitor_topic),
        snapshot_rx.clone(),
        stopped(stop_rx.clone()),
    ));
    // The link disconnects only once the republisher has queued its
    // farewell, so `unknown` reaches the broker before the DISCONNECT.
    let link_stop = {
        let stop_rx = stop_rx.clone();
        async move {
            stopped(stop_rx).await;
            if republisher.await.is_err() {
                tracing::error!("republisher task failed");
            }
        }
    };
    let link = tokio::spawn(mqtt::run(
        client.clone(),
        eventloop,
        Topics::new(&config.mqtt),
        input_tx.clone(),
        link_stop,
    ));
    let ticker = tokio::spawn(tick(input_tx, stopped(stop_rx.clone())));

    let ctx = Ctx {
        base: config.web.base_path.clone(),
        tz: TimeZone::system(),
        thresholds: config.health.clone(),
    };
    let (zones_tx, zones_rx) = watch::channel(Arc::new(Vec::new()));
    let (updates_tx, _) = broadcast::channel(ZONE_UPDATES_CAPACITY);
    tokio::spawn(zones::publish(
        ZoneCache::new(ctx.clone()),
        snapshot_rx.clone(),
        zones_tx,
        updates_tx.clone(),
    ));

    let (commands_tx, commands_rx) = mpsc::channel(COMMAND_CAPACITY);
    tokio::spawn(forward_commands(
        client,
        format!("{}/remote", config.mqtt.topic),
        commands_rx,
    ));

    let listener = TcpListener::bind(config.web.listen)
        .await
        .with_context(|| format!("cannot listen on {}", config.web.listen))?;
    tracing::info!(
        "serving http://{}{}/",
        config.web.listen,
        config.web.base_path
    );
    let app = web::router(AppState {
        ctx,
        snapshots: snapshot_rx,
        zones: zones_rx,
        updates: updates_tx,
        commands: commands_tx,
        stopping: stop_rx.clone(),
    });
    let server = tokio::spawn(
        axum::serve(listener, app)
            .with_graceful_shutdown(stopped(stop_rx))
            .into_future(),
    );

    run_engine(engine, input_rx, &snapshot_tx, &writer).await;

    link.await.context("MQTT task failed")?;
    ticker.await.context("tick task failed")?;
    server
        .await
        .context("HTTP task failed")?
        .context("HTTP server failed")?;
    drop(writer);
    Ok(())
}

/// Publishes page commands to Shairport Sync's remote control topic.
async fn forward_commands(
    client: AsyncClient,
    topic: String,
    mut commands: mpsc::Receiver<RemoteCommand>,
) {
    while let Some(cmd) = commands.recv().await {
        tracing::info!("command: {cmd}");
        if let Err(e) = client.publish(&topic, QoS::AtLeastOnce, false, cmd).await {
            tracing::error!("cannot publish {cmd} to {topic}: {e}");
        }
    }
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
