//! Render tests: each state shows its text, and nothing is ever truncated
//! or shows an identifier.

use std::sync::Arc;
use std::time::Instant;

use jiff::tz::TimeZone;

use super::*;
use crate::engine::events::{Event, Kind};
use crate::engine::health::{Cause, Health};
use crate::engine::history::Point;
use crate::engine::smooth::Smoothed;
use crate::engine::window::{Faults, Figures};
use crate::model::StreamType;
use crate::snapshot::{Cover, NowPlaying};
use crate::web::zones::ZoneCache;

pub const SESSION_ID: u64 = 987_654_321;
/// 2026-12-20 20:57:00 in Madrid.
pub const NOW: f64 = 1_797_796_620.0;

pub fn ctx() -> Ctx {
    Ctx {
        base: "/airplay".into(),
        tz: TimeZone::get("Europe/Madrid").unwrap(),
        thresholds: config::Health::default(),
    }
}

fn figures() -> Figures {
    Figures {
        session: SESSION_ID,
        window_secs: 2.0,
        sync_error_ms: Some(0.42),
        corrections_ppm: Some(14.0),
        input_kbit_s: Some(256.0),
        min_dac_queue_ms: Some(116.0),
        min_buffer_ms: Some(1600.0),
        faults: Faults {
            missing_packets: Some(0),
            resyncs: Some(0),
            underruns: Some(0),
        },
    }
}

/// Differs from the raw window where a test needs to tell them apart.
fn smoothed() -> Smoothed {
    Smoothed {
        corrections_ppm: Some(12.0),
        min_input_kbit_s: Some(240.0),
        max_input_kbit_s: Some(270.0),
        min_dac_queue_ms: Some(104.0),
        min_buffer_ms: Some(1550.0),
    }
}

fn health(level: Level, cause: Cause, reason: &str) -> Option<Health> {
    Some(Health {
        level,
        cause,
        reason: reason.into(),
    })
}

/// A snapshot of a healthy, playing player.
pub fn playing() -> Snapshot {
    Snapshot {
        at: NOW,
        player: "Living room".into(),
        state: PlayerState::Playing,
        health: health(Level::Clean, Cause::Clean, "Audio clean"),
        broker_connected: true,
        now_playing: NowPlaying {
            title: Some(
                "A Very Long Song Title That Has To Wrap Instead Of Being Cut Off At The Edge"
                    .into(),
            ),
            artist: Some("Artist".into()),
            album: Some("Album".into()),
            client_name: Some("Test iPhone".into()),
            stream_type: Some(StreamType::Buffered),
            source_format: Some("AAC 48 kHz".into()),
            output_format: Some("S32_LE 48 kHz".into()),
            volume: Some(-20.0),
            muted: false,
            cover_hash: Some("0123456789abcdef".into()),
        },
        figures: Some(figures()),
        smoothed: Some(smoothed()),
        history_faults: 0,
        history_window_secs: 600,
        history: (0..10)
            .map(|i| Point {
                at: Instant::now(),
                ts: NOW - 20.0 + 2.0 * i as f64,
                sync_error_ms: Some(0.1 * i as f64),
                min_dac_queue_ms: None,
                level: Some(Level::Clean),
                faults: 0,
            })
            .collect(),
        events: vec![Event {
            id: 1,
            ts: (NOW - 960.0) as i64,
            kind: Kind::StartedPlaying,
            severity: Kind::StartedPlaying.severity(),
            title: "Started playing".into(),
            detail: "Test iPhone · AAC 48 kHz".into(),
        }],
        last_seen: Some(NOW - 1.0),
        last_stats: Some(NOW - 2.0),
        cover: Some(Arc::new(
            Cover::new(bytes::Bytes::from_static(b"\xFF\xD8\xFFdata")).unwrap(),
        )),
    }
}

fn with_state(state: PlayerState, health: Option<Health>) -> Snapshot {
    Snapshot {
        state,
        health,
        ..playing()
    }
}

fn page_html(s: &Snapshot) -> String {
    let mut cache = ZoneCache::new(ctx());
    cache.update(s);
    page(&ctx(), &s.player, &cache.all()).into_string()
}

fn zone(z: Zone, s: &Snapshot) -> String {
    render_zone(z, &ctx(), s).into_string()
}

/// Checks the hard rules on any rendered page.
fn assert_clean(html: &str) {
    assert!(!html.contains('\u{2026}'), "ellipsis");
    assert!(!html.contains("..."), "ellipsis");
    assert!(!html.contains("ellipsis"), "text-overflow: ellipsis");
    assert!(!html.contains(&SESSION_ID.to_string()), "session id");
    assert!(
        !html.contains(">na<") && !html.contains("\u{2014}<"),
        "placeholder figure"
    );
}

/// The labels of the figures and counters, in page order.
fn stat_labels(stats: &str) -> Vec<&str> {
    let after = |sep: &'static str| {
        stats
            .split(sep)
            .skip(1)
            .map(|t| t.split('<').next().unwrap())
    };
    after(r#"<div class="figure"><span class="label">"#)
        .chain(after(r#"<span class="chip">"#).map(|t| t.trim_end_matches([' ', '0'])))
        .collect()
}

/// Everything keeps its place, with an empty plot and blank values.
fn assert_no_stats(s: &Snapshot) {
    let stats = zone(Zone::Stats, s);
    assert!(stats.contains(r#"class="stats dim""#), "{stats}");
    assert!(stats.contains(r#"class="plot""#), "{stats}");
    assert!(!stats.contains("<polyline"), "{stats}");
    assert_eq!(
        stat_labels(&stats),
        stat_labels(&zone(Zone::Stats, &playing()))
    );
    assert_eq!(
        stats.matches("<span class=\"value\">\u{a0}</span>").count(),
        6
    );
    assert_eq!(stats.matches(r#"<span class="blank">0</span>"#).count(), 3);
}

#[test]
fn playing_clean() {
    let s = playing();
    let html = page_html(&s);
    assert_clean(&html);
    assert_eq!(
        html.matches(r#"<details class="fold">"#).count(),
        2,
        "stats and events start folded"
    );
    let title = zone(Zone::Title, &s);
    assert!(title.contains(r#"data-accent="green""#));
    assert!(title.contains("Living room") && title.contains(">Playing<"));
    assert!(title.contains("Test iPhone · AirPlay 2 Buffered"));
    let action = zone(Zone::Action, &s);
    assert!(action.contains("Now playing"));
    assert!(action.contains(r#"<p class="track-format">AAC 48 kHz</p>"#));
    assert!(!action.contains("S32_LE") && !action.contains("ALSA"));
    assert!(action.contains(r#"<p class="track-sub">Artist</p><p class="track-sub">Album</p>"#));
    assert!(action.contains(r#"aria-label="Pause""#) && action.contains("/airplay/cmd/pause"));
    assert!(!action.contains("disabled"));
    assert!(action.contains(r#"src="/airplay/cover?h=0123456789abcdef""#));
    assert_eq!(html.matches(r#"role="status""#).count(), 1, "one status");
    assert!(!html.contains("Audio clean"));
    let stats = zone(Zone::Stats, &s);
    assert_eq!(
        stat_labels(&stats),
        [
            "Input bitrate",
            "Min buffer",
            "Sync error",
            "Corrections",
            "Min DAC queue",
            "DAC format",
            "Missing packets",
            "Resyncs",
            "Underruns",
            "0 dropouts in 10 min"
        ]
    );
    for text in [
        r#">240–270 <span class="unit">kbit/s"#,
        r#">1,550 <span class="unit">ms"#,
        r#">0.4 <span class="unit">ms"#,
        r#">12 <span class="unit">ppm"#,
        r#">104 <span class="unit">ms"#,
        r#"S32_LE <span class="unit">48 kHz</span>"#,
        "Missing packets 0",
        "Resyncs 0",
        "Underruns 0",
        "0 dropouts in 10 min",
    ] {
        assert!(stats.contains(text), "{text} in {stats}");
    }
    assert!(
        !stats.contains(">116"),
        "tiles show the smoothed figures, not the latest window"
    );
    assert!(!stats.contains("class=\"stats dim\""));
    let events = zone(Zone::Events, &s);
    assert!(
        events.contains("Started playing")
            && events.contains("20:41")
            && events.contains(r#"data-severity="ok""#)
    );
}

#[test]
fn playing_degraded() {
    let mut s = with_state(
        PlayerState::Playing,
        health(Level::Degraded, Cause::Dropouts, "2 dropouts"),
    );
    let f = s.figures.as_mut().unwrap();
    f.faults.missing_packets = Some(2);
    s.history_faults = 2;
    let title = zone(Zone::Title, &s);
    assert!(title.contains(r#"data-accent="amber""#) && title.contains(">2 dropouts<"));
    let stats = zone(Zone::Stats, &s);
    assert!(
        stats.contains(r#"<span class="chip warn">Missing packets 2</span>"#),
        "{stats}"
    );
    assert!(stats.contains("2 dropouts in 10 min"));
    assert_clean(&page_html(&s));
}

#[test]
fn playing_faulty_is_red() {
    let s = with_state(
        PlayerState::Playing,
        health(Level::Faulty, Cause::BufferLow, "Output buffer running low"),
    );
    let title = zone(Zone::Title, &s);
    assert!(title.contains(r#"data-accent="red""#) && title.contains(">Low buffer<"));
}

#[test]
fn pill_has_at_most_two_words() {
    let problem = |level, cause, reason| (PlayerState::Playing, health(level, cause, reason));
    let mut cases = vec![
        problem(Level::Degraded, Cause::Dropouts, "12 dropouts"),
        problem(
            Level::Degraded,
            Cause::BufferLow,
            "Output buffer running low",
        ),
        problem(Level::Degraded, Cause::SyncErrorHigh, "Sync error high"),
        problem(Level::Degraded, Cause::Muted, "Muted"),
        problem(Level::Clean, Cause::Clean, "Audio clean"),
    ];
    for state in [
        PlayerState::Stalled,
        PlayerState::Idle,
        PlayerState::Down,
        PlayerState::Unknown,
    ] {
        cases.push((state, None));
    }
    for (state, health) in cases {
        for broker_connected in [true, false] {
            let s = Snapshot {
                broker_connected,
                ..with_state(state, health.clone())
            };
            let pill = crate::web::view::present(&s).pill;
            assert!(pill.split_whitespace().count() <= 2, "{pill}");
        }
    }
}

#[test]
fn thresholds_color_figures() {
    let mut s = playing();
    s.smoothed.as_mut().unwrap().min_dac_queue_ms = Some(9.0);
    s.figures.as_mut().unwrap().sync_error_ms = Some(-6.8);
    let stats = zone(Zone::Stats, &s);
    assert!(
        stats.contains(r#"<span class="value warn">9 <span class="unit">ms</span>"#),
        "{stats}"
    );
    assert!(stats.contains("\u{2212}6.8"));
}

#[test]
fn stalled() {
    let s = with_state(
        PlayerState::Stalled,
        health(Level::Faulty, Cause::Stalled, "No statistics for 9 s"),
    );
    let title = zone(Zone::Title, &s);
    assert!(title.contains(">Stalled<") && title.contains(r#"data-accent="amber""#));
    assert!(!zone(Zone::Action, &s).contains("disabled"));
    assert_clean(&page_html(&s));
}

#[test]
fn idle() {
    let s = with_state(PlayerState::Idle, None);
    let title = zone(Zone::Title, &s);
    assert!(title.contains(">Idle<") && title.contains(r#"data-accent="neutral""#));
    assert!(title.contains("Last seen 20:56 · 1 s ago"));
    let action = zone(Zone::Action, &s);
    assert!(
        action.contains("Was playing")
            && action.contains(r#"aria-label="Play""#)
            && !action.contains("disabled")
    );
    assert!(zone(Zone::Stats, &s).contains("class=\"stats dim\""));
    assert_clean(&page_html(&s));
}

#[test]
fn down() {
    let mut s = with_state(
        PlayerState::Down,
        health(Level::Faulty, Cause::ConnectionLost, "Connection lost"),
    );
    s.last_seen = Some(NOW - 180.0);
    let title = zone(Zone::Title, &s);
    assert!(title.contains(">Down<") && title.contains(r#"data-accent="red""#));
    assert!(title.contains("Last seen 20:54 · 3 min ago"));
    assert_eq!(zone(Zone::Action, &s).matches("disabled").count(), 4);
    let stats = zone(Zone::Stats, &s);
    assert!(stats.contains("class=\"stats dim\""));
    assert_clean(&page_html(&s));
}

#[test]
fn an_unknown_figure_is_blank() {
    let mut s = playing();
    s.smoothed.as_mut().unwrap().min_input_kbit_s = None;
    let stats = zone(Zone::Stats, &s);
    assert_eq!(
        stat_labels(&stats),
        stat_labels(&zone(Zone::Stats, &playing()))
    );
    assert!(stats.contains("Input bitrate</span><span class=\"value\">\u{a0}</span>"));
}

#[test]
fn outdated_statistics_are_removed() {
    for state in [PlayerState::Down, PlayerState::Unknown, PlayerState::Idle] {
        let mut s = with_state(state, None);
        s.figures = None;
        s.smoothed = None;
        s.history = vec![];
        assert_no_stats(&s);
        assert_clean(&page_html(&s));
    }
}

#[test]
fn unknown() {
    let mut s = with_state(PlayerState::Unknown, None);
    s.broker_connected = false;
    assert!(zone(Zone::Title, &s).contains(">No broker<"));
    s.broker_connected = true;
    assert!(zone(Zone::Title, &s).contains(">Unknown<"));
    assert_eq!(zone(Zone::Action, &s).matches("disabled").count(), 4);
}

#[test]
fn empty_start() {
    let s = Snapshot {
        state: PlayerState::Unknown,
        health: None,
        broker_connected: false,
        now_playing: NowPlaying::default(),
        figures: None,
        smoothed: None,
        history: vec![],
        events: vec![],
        last_seen: None,
        last_stats: None,
        cover: None,
        ..playing()
    };
    let html = page_html(&s);
    assert_clean(&html);
    assert!(html.contains("Nothing playing") && html.contains("No track information"));
    assert!(html.contains("No events yet."));
    assert!(html.contains("Not seen since the monitor started"));
    assert_no_stats(&s);
    assert!(!html.contains("<img"), "no cover: placeholder only");
}

#[test]
fn page_shell() {
    let html = page_html(&playing());
    assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(html.contains(r#"hx-ext="sse" sse-connect="/airplay/sse""#));
    for z in Zone::ALL {
        assert!(
            html.contains(&format!(r#"id="{0}""#, z.name())),
            "{}",
            z.name()
        );
        assert!(
            html.contains(&format!(r#"sse-swap="{0}""#, z.name())),
            "{}",
            z.name()
        );
    }
    // No view transitions: on iOS Safari they tear the page while scrolling.
    assert!(html.contains(r#"hx-swap="outerHTML settle:0ms""#));
    assert!(!html.contains("transition:true"));
    assert!(html.contains("viewport-fit=cover"));
    assert!(
        html.contains(
            r#"name="apple-mobile-web-app-status-bar-style" content="black-translucent""#
        )
    );
    assert!(html.contains("/airplay/assets/style.css?v="));
    assert!(html.contains(r#"<section class="card" aria-label="Now playing and controls">"#));
}

#[test]
fn no_ellipsis_in_the_stylesheet() {
    let css = include_str!("../../../assets/style.css");
    assert!(!css.contains("ellipsis"));
}

#[test]
fn zones_swap_without_a_settle_delay() {
    // With htmx's default 20 ms, the second of two quick updates is lost.
    for z in Zone::ALL {
        let html = zone(z, &playing());
        assert!(html.contains(r#"hx-swap="outerHTML settle:0ms""#), "{html}");
    }
}
