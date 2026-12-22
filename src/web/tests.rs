//! Routes, and the freshness rules of spec §7.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use tokio::sync::{broadcast, mpsc, watch};
use tower::ServiceExt;

use super::*;
use crate::web::view::tests::{NOW, ctx, playing};
use crate::web::zones::ZoneCache;

struct App {
    router: Router,
    snapshots: watch::Sender<Arc<Snapshot>>,
    commands: mpsc::Receiver<RemoteCommand>,
}

fn app(snapshot: Snapshot) -> App {
    let (snapshots, snapshot_rx) = watch::channel(Arc::new(snapshot));
    let mut cache = ZoneCache::new(ctx());
    cache.update(&snapshot_rx.borrow());
    let (_zones_tx, zones) = watch::channel(Arc::new(cache.all()));
    let (updates, _) = broadcast::channel(8);
    let (commands_tx, commands) = mpsc::channel(8);
    let (_stop_tx, stopping) = watch::channel(false);
    std::mem::forget(_zones_tx);
    std::mem::forget(_stop_tx);
    let router = router(AppState {
        ctx: ctx(),
        snapshots: snapshot_rx,
        zones,
        updates,
        commands: commands_tx,
        stopping,
    });
    App {
        router,
        snapshots,
        commands,
    }
}

async fn send(app: &App, method: &str, uri: &str) -> axum::response::Response {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .unwrap();
    app.router.clone().oneshot(req).await.unwrap()
}

async fn body(r: axum::response::Response) -> String {
    String::from_utf8(r.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
}

#[tokio::test]
async fn page_is_complete_without_sse() {
    let a = app(playing());
    let r = send(&a, "GET", "/airplay/").await;
    assert_eq!(r.status(), StatusCode::OK);
    let html = body(r).await;
    assert!(html.contains(">Playing<") && html.contains("Recent events"));
    let r = send(&a, "GET", "/airplay").await;
    assert_eq!(r.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(r.headers()[header::LOCATION], "/airplay/");
    assert_eq!(send(&a, "GET", "/").await.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn commands_are_published() {
    let mut a = app(playing());
    for (action, cmd) in [
        ("play", "play"),
        ("pause", "pause"),
        ("playpause", "playpause"),
        ("next", "nextitem"),
        ("prev", "previtem"),
        ("stop", "stop"),
    ] {
        let r = send(&a, "POST", &format!("/airplay/cmd/{action}")).await;
        assert_eq!(r.status(), StatusCode::NO_CONTENT, "{action}");
        assert_eq!(a.commands.try_recv().unwrap(), cmd);
    }
    assert_eq!(
        send(&a, "POST", "/airplay/cmd/volumeup").await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(&a, "GET", "/airplay/cmd/play").await.status(),
        StatusCode::METHOD_NOT_ALLOWED
    );
}

#[tokio::test]
async fn commands_are_refused_when_the_player_is_unavailable() {
    for state in [
        PlayerState::Down,
        PlayerState::Stopped,
        PlayerState::Unknown,
    ] {
        let mut a = app(Snapshot { state, ..playing() });
        assert_eq!(
            send(&a, "POST", "/airplay/cmd/play").await.status(),
            StatusCode::CONFLICT
        );
        assert!(a.commands.try_recv().is_err(), "nothing published");
    }
    let mut a = app(Snapshot {
        state: PlayerState::Stalled,
        ..playing()
    });
    assert_eq!(
        send(&a, "POST", "/airplay/cmd/stop").await.status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(a.commands.try_recv().unwrap(), "stop");
}

#[tokio::test]
async fn cover() {
    let a = app(playing());
    let hash = playing().cover.unwrap().hash.clone();
    let r = send(&a, "GET", &format!("/airplay/cover?h={hash}")).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers()[header::CONTENT_TYPE], "image/jpeg");
    assert_eq!(r.headers()[header::ETAG], format!("\"{hash}\""));
    assert!(
        r.headers()[header::CACHE_CONTROL]
            .to_str()
            .unwrap()
            .contains("immutable")
    );
    assert_eq!(
        &r.into_body().collect().await.unwrap().to_bytes()[..],
        b"\xFF\xD8\xFFdata"
    );

    let req = Request::get("/airplay/cover")
        .header(header::IF_NONE_MATCH, format!("\"{hash}\""))
        .body(Body::empty())
        .unwrap();
    let r = a.router.clone().oneshot(req).await.unwrap();
    assert_eq!(r.status(), StatusCode::NOT_MODIFIED);

    let a = app(Snapshot {
        cover: None,
        ..playing()
    });
    assert_eq!(
        send(&a, "GET", "/airplay/cover").await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn snapshot_api() {
    let a = app(playing());
    let r = send(&a, "GET", "/airplay/api/snapshot").await;
    assert_eq!(r.headers()[header::CONTENT_TYPE], "application/json");
    let v: serde_json::Value = serde_json::from_str(&body(r).await).unwrap();
    assert_eq!(v["state"], "playing");
    assert_eq!(v["health"]["level"], "clean");
    assert_eq!(v["now_playing"]["client_name"], "Test iPhone");
    assert!(v.get("cover").is_none());
}

#[tokio::test]
async fn assets_and_manifest() {
    let a = app(playing());
    for (name, ty) in [
        ("style.css", "text/css"),
        ("connection.js", "text/javascript"),
        ("icon.svg", "image/svg+xml"),
        ("apple-touch-icon.png", "image/png"),
        ("icon-192.png", "image/png"),
        ("icon-512.png", "image/png"),
    ] {
        let r = send(&a, "GET", &format!("/airplay/assets/{name}?v=1")).await;
        assert_eq!(r.status(), StatusCode::OK, "{name}");
        assert!(
            r.headers()[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with(ty)
        );
        assert!(
            r.headers()[header::CACHE_CONTROL]
                .to_str()
                .unwrap()
                .contains("max-age=31536000")
        );
    }
    assert_eq!(
        send(&a, "GET", "/airplay/assets/nope.js").await.status(),
        StatusCode::NOT_FOUND
    );
    let r = send(&a, "GET", "/airplay/manifest.webmanifest").await;
    let m: serde_json::Value = serde_json::from_str(&body(r).await).unwrap();
    assert_eq!(m["display"], "standalone");
    assert_eq!(m["start_url"], "/airplay/");
    assert_eq!(m["name"], "Living room");
}

#[tokio::test]
async fn healthz() {
    let a = app(playing());
    assert_eq!(
        send(&a, "GET", "/airplay/healthz").await.status(),
        StatusCode::OK
    );
    a.snapshots.send_replace(Arc::new(Snapshot {
        broker_connected: false,
        ..playing()
    }));
    assert_eq!(
        send(&a, "GET", "/airplay/healthz").await.status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    let App {
        router, snapshots, ..
    } = a;
    drop(snapshots);
    let r = router
        .oneshot(
            Request::get("/airplay/healthz")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn sse_sends_every_zone_on_connect() {
    let a = app(playing());
    let r = send(&a, "GET", "/airplay/sse").await;
    assert_eq!(r.headers()[header::CONTENT_TYPE], "text/event-stream");
    let mut body = r.into_body();
    let mut text = String::new();
    while Zone::ALL
        .iter()
        .any(|z| !text.contains(&format!("event: {}\n", z.name())))
    {
        let frame = body.frame().await.unwrap().unwrap();
        text.push_str(std::str::from_utf8(frame.data_ref().unwrap()).unwrap());
    }
    assert!(
        text.contains("event: title\ndata: <header class=\"title\" id=\"title\""),
        "{text}"
    );
}

/// The page tells a dead stream from a quiet one by these.
#[tokio::test(start_paused = true)]
async fn an_idle_stream_sends_pings() {
    let a = app(playing());
    let mut body = send(&a, "GET", "/airplay/sse").await.into_body();
    let mut text = String::new();
    while !text.contains("event: ping\ndata: ok\n\n") {
        let frame = tokio::time::timeout(SSE_KEEP_ALIVE * 2, body.frame());
        let frame = frame.await.expect("a ping").unwrap().unwrap();
        text.push_str(std::str::from_utf8(frame.data_ref().unwrap()).unwrap());
    }
}

#[tokio::test]
async fn offline_page_needs_nothing_from_the_server() {
    let a = app(playing());
    let r = send(&a, "GET", "/airplay/offline").await;
    assert_eq!(r.status(), StatusCode::OK);
    let html = body(r).await;
    assert!(html.contains(r#"<div class="unreachable" role="alert">"#));
    assert!(html.contains("Server unreachable"));
    assert!(html.contains(".unreachable {") && html.contains("reloadWhenReachable"));
    for external in [" src=", " href=", "url(", "@import"] {
        assert!(!html.contains(external), "{external}");
    }
}

#[tokio::test]
async fn page_hides_the_unreachable_message() {
    let a = app(playing());
    let html = body(send(&a, "GET", "/airplay/").await).await;
    assert!(html.contains(r#"<div class="unreachable" role="alert" hidden>"#));
    assert!(html.contains("/airplay/assets/connection.js?v="));
}

#[tokio::test]
async fn service_worker_is_served_beside_the_page() {
    let a = app(playing());
    let r = send(&a, "GET", "/airplay/sw.js").await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(
        r.headers()[header::CONTENT_TYPE],
        "text/javascript; charset=utf-8"
    );
    assert_eq!(r.headers()[header::CACHE_CONTROL], "no-cache");
    let js = body(r).await;
    assert!(js.starts_with(&format!("const VERSION = \"{}\";\n", crate::VERSION)));
}

#[test]
fn base_path_can_be_empty() {
    let mut c = ctx();
    c.base = String::new();
    assert_eq!(
        c.asset("style.css"),
        format!("/assets/style.css?v={}", crate::VERSION)
    );
}

// Freshness (spec §7)

fn idle_at(at: f64) -> Snapshot {
    Snapshot {
        at,
        state: PlayerState::Idle,
        health: None,
        last_seen: Some(NOW - 119.0),
        ..playing()
    }
}

#[test]
fn ticks_push_only_when_rendered_text_changes() {
    let mut cache = ZoneCache::new(ctx());
    assert_eq!(
        cache.update(&idle_at(NOW)).len(),
        Zone::ALL.len(),
        "everything at first"
    );
    // 119 s → 120 s: "1 min ago" rolls over to "2 min ago".
    let changed = cache.update(&idle_at(NOW + 1.0));
    let names: Vec<_> = changed.iter().map(|(z, _)| *z).collect();
    assert_eq!(names, vec![Zone::Title]);
    assert!(changed[0].1.contains("2 min ago"));
    // Same text: nothing to push.
    assert!(cache.update(&idle_at(NOW + 2.0)).is_empty());
    // The plot's time axis moves on, in 10 s steps.
    let names = |changed: Vec<(Zone, String)>| changed.into_iter().map(|(z, _)| z);
    assert!(names(cache.update(&idle_at(NOW + 30.0))).eq([Zone::Stats]));
    assert!(cache.update(&idle_at(NOW + 39.0)).is_empty());
}

#[test]
fn while_playing_ticks_push_nothing() {
    let mut cache = ZoneCache::new(ctx());
    cache.update(&Snapshot {
        at: NOW,
        ..playing()
    });
    let changed = cache.update(&Snapshot {
        at: NOW + 1.0,
        ..playing()
    });
    assert!(changed.is_empty(), "{changed:?}");
}
