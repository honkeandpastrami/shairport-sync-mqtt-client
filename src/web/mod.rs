//! HTTP: the page, its SSE stream, commands, cover, snapshot API, assets
//! (spec §9.1). Every route is under `web.base_path`. No authentication: the
//! service binds to localhost and access control is the reverse proxy's job.

mod assets;
pub mod view;
pub mod zones;

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use futures_util::{Stream, StreamExt, stream};
use serde::Deserialize;
use tokio::sync::{broadcast, mpsc, watch};
use tokio_stream::wrappers::BroadcastStream;

use crate::engine::state::PlayerState;
use crate::snapshot::Snapshot;
use view::{Ctx, Zone};
use zones::ZoneSet;

/// How long the stream may be idle before a `ping` event. The page takes a
/// longer silence for a dead connection (`SILENT_MS` in connection.js).
const SSE_KEEP_ALIVE: Duration = Duration::from_secs(15);

/// A Shairport Sync remote command, published to `<topic>/remote`.
pub type RemoteCommand = &'static str;

#[derive(Clone)]
pub struct AppState {
    pub ctx: Ctx,
    pub snapshots: watch::Receiver<Arc<Snapshot>>,
    pub zones: watch::Receiver<Arc<ZoneSet>>,
    pub updates: broadcast::Sender<(Zone, String)>,
    pub commands: mpsc::Sender<RemoteCommand>,
    /// Resolves when the service is stopping; ends open SSE streams.
    pub stopping: watch::Receiver<bool>,
}

pub fn router(state: AppState) -> Router {
    let base = state.ctx.base.clone();
    let path = |p: &str| format!("{base}{p}");
    let mut router = Router::new()
        .route(&path("/"), get(page))
        .route(&path("/sse"), get(sse))
        .route(&path("/cmd/{action}"), post(command))
        .route(&path("/cover"), get(cover))
        .route(&path("/api/snapshot"), get(snapshot))
        .route(&path("/assets/{name}"), get(asset))
        .route(&path("/manifest.webmanifest"), get(manifest))
        .route(&path("/offline"), get(offline))
        .route(&path("/sw.js"), get(service_worker))
        .route(&path("/healthz"), get(healthz));
    if !base.is_empty() {
        let to = path("/");
        router = router.route(&base, get(move || async move { Redirect::permanent(&to) }));
    }
    router.with_state(state)
}

async fn page(State(st): State<AppState>) -> Html<String> {
    let player = st.snapshots.borrow().player.clone();
    let zones = st.zones.borrow().clone();
    Html(view::page(&st.ctx, &player, &zones).into_string())
}

fn sse_event((zone, html): (Zone, String)) -> Result<SseEvent, Infallible> {
    Ok(SseEvent::default().event(zone.name()).data(html))
}

/// Every zone on connect, then the zones that change. A client that falls
/// behind gets every zone again.
async fn sse(State(st): State<AppState>) -> Sse<impl Stream<Item = Result<SseEvent, Infallible>>> {
    // Subscribe before reading the current set, so nothing is missed.
    let updates = BroadcastStream::new(st.updates.subscribe());
    let initial = st.zones.borrow().as_ref().clone();
    let zones = st.zones.clone();
    let later = updates.flat_map(move |update| {
        let events: Vec<(Zone, String)> = match update {
            Ok(update) => vec![update],
            Err(_lagged) => zones.borrow().as_ref().clone(),
        };
        stream::iter(events)
    });
    let events = stream::iter(initial)
        .chain(later)
        .map(sse_event)
        .take_until(stopped(st.stopping));
    // A named event, because scripts can't see SSE comments.
    let ping = SseEvent::default().event("ping").data("ok");
    Sse::new(events).keep_alive(KeepAlive::new().interval(SSE_KEEP_ALIVE).event(ping))
}

async fn stopped(mut stopping: watch::Receiver<bool>) {
    let _ = stopping.wait_for(|stop| *stop).await;
}

/// The remote command for a page action.
fn remote_command(action: &str) -> Option<RemoteCommand> {
    Some(match action {
        "play" => "play",
        "pause" => "pause",
        "playpause" => "playpause",
        "next" => "nextitem",
        "prev" => "previtem",
        "stop" => "stop",
        _ => return None,
    })
}

async fn command(State(st): State<AppState>, Path(action): Path<String>) -> StatusCode {
    let Some(cmd) = remote_command(&action) else {
        return StatusCode::NOT_FOUND;
    };
    let state = st.snapshots.borrow().state;
    if matches!(
        state,
        PlayerState::Down | PlayerState::Stopped | PlayerState::Unknown
    ) {
        return StatusCode::CONFLICT;
    }
    match st.commands.send(cmd).await {
        Ok(()) => StatusCode::NO_CONTENT,
        Err(_) => StatusCode::SERVICE_UNAVAILABLE,
    }
}

#[derive(Deserialize)]
struct CoverQuery {
    h: Option<String>,
}

async fn cover(
    State(st): State<AppState>,
    Query(q): Query<CoverQuery>,
    headers: HeaderMap,
) -> Response {
    let Some(cover) = st.snapshots.borrow().cover.clone() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let etag = format!("\"{}\"", cover.hash);
    // The page links the cover by hash, so a matching URL never changes.
    let cache = if q.h.as_deref() == Some(cover.hash.as_str()) {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let not_modified = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|t| t.trim() == etag));
    let head = [
        (header::ETAG, etag.clone()),
        (header::CACHE_CONTROL, cache.to_string()),
    ];
    if not_modified {
        return (StatusCode::NOT_MODIFIED, head).into_response();
    }
    let mut response = (head, cover.data.clone()).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(cover.content_type),
    );
    response
}

async fn snapshot(State(st): State<AppState>) -> Response {
    let snapshot = st.snapshots.borrow().clone();
    match serde_json::to_string(&*snapshot) {
        Ok(json) => ([(header::CONTENT_TYPE, "application/json")], json).into_response(),
        Err(e) => {
            tracing::error!("cannot encode snapshot: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn asset(Path(name): Path<String>) -> Response {
    match assets::get(&name) {
        Some(a) => (
            [
                (header::CONTENT_TYPE, a.content_type),
                (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
            ],
            a.data,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn manifest(State(st): State<AppState>) -> Response {
    let player = st.snapshots.borrow().player.clone();
    let json = assets::manifest(&st.ctx, &player);
    ([(header::CONTENT_TYPE, "application/manifest+json")], json).into_response()
}

/// The page the service worker shows when the server can't be reached.
async fn offline(State(st): State<AppState>) -> Html<String> {
    let player = st.snapshots.borrow().player.clone();
    Html(view::offline(&player).into_string())
}

/// Served beside the page, not under `/assets/`: a service worker only
/// controls pages at or below its own path.
async fn service_worker() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        assets::service_worker(),
    )
        .into_response()
}

/// 200 while the engine runs and the broker connection is up.
async fn healthz(State(st): State<AppState>) -> (StatusCode, &'static str) {
    if st.snapshots.has_changed().is_err() {
        return (StatusCode::SERVICE_UNAVAILABLE, "engine stopped\n");
    }
    if !st.snapshots.borrow().broker_connected {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "MQTT broker not connected\n",
        );
    }
    (StatusCode::OK, "ok\n")
}

#[cfg(test)]
mod tests;
