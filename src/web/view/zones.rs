//! The page's zones. Each renders to one element whose id is the zone name,
//! which is also its SSE event name, so a push replaces it in place.
//!
//! The spec's `action` and `stats` zones are each split in two so that the
//! parts that change every second (the status box during a stall, the
//! "updated N s ago" label) are pushed without the rest: re-sending the cover
//! would collapse it if enlarged, and re-sending the plot is wasteful.

use maud::{Html, html};

use super::{Ctx, icons, num, plot, present, timefmt};
use crate::engine::events::Severity;
use crate::engine::smooth::Smoothed;
use crate::engine::window::Figures;
use crate::model::DeviceState;
use crate::snapshot::Snapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Zone {
    Title,
    Action,
    Status,
    StatsLabel,
    Stats,
    Events,
}

impl Zone {
    pub const ALL: [Zone; 6] = [
        Zone::Title,
        Zone::Action,
        Zone::Status,
        Zone::StatsLabel,
        Zone::Stats,
        Zone::Events,
    ];

    /// Element id and SSE event name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Action => "action",
            Self::Status => "status",
            Self::StatsLabel => "stats-label",
            Self::Stats => "stats",
            Self::Events => "events",
        }
    }
}

const SWAP: &str = "outerHTML transition:true";

pub fn render(zone: Zone, ctx: &Ctx, s: &Snapshot) -> Html {
    match zone {
        Zone::Title => title(ctx, s),
        Zone::Action => action(ctx, s),
        Zone::Status => status(s),
        Zone::StatsLabel => stats_label(ctx, s),
        Zone::Stats => stats(ctx, s),
        Zone::Events => events(ctx, s),
    }
}

fn title(ctx: &Ctx, s: &Snapshot) -> Html {
    let p = present(s);
    let subtitle = if p.active {
        let parts: Vec<&str> = [
            s.now_playing.client_name.as_deref(),
            s.now_playing.stream_type.map(|t| t.label()),
        ]
        .into_iter()
        .flatten()
        .collect();
        if parts.is_empty() {
            "Playing".to_string()
        } else {
            parts.join(" · ")
        }
    } else {
        match s.last_seen {
            Some(seen) => {
                let moment = timefmt::moment(seen, s.at, &ctx.tz);
                let relative = timefmt::relative(seen, s.at, &ctx.tz);
                if relative == moment {
                    format!("Last seen {moment}")
                } else {
                    format!("Last seen {moment} · {relative}")
                }
            }
            None => "Not seen since the monitor started".to_string(),
        }
    };
    html! {
        header #title.title data-accent=(p.accent.as_str()) sse-swap="title" hx-swap=(SWAP) {
            div.title-text {
                h1 { (s.player) }
                p.subtitle { (subtitle) }
            }
            div.pill {
                span.dot {}
                span { (p.pill) }
            }
        }
    }
}

fn action(ctx: &Ctx, s: &Snapshot) -> Html {
    let p = present(s);
    let np = &s.now_playing;
    let label = match (p.active, np.title.is_some()) {
        (true, _) => "Now playing",
        (false, true) => "Was playing",
        (false, false) => "Nothing playing",
    };
    let artist_album: Vec<&str> = [np.artist.as_deref(), np.album.as_deref()]
        .into_iter()
        .flatten()
        .collect();
    let format_line = {
        let conversion: Vec<&str> = [np.source_format.as_deref(), np.output_format.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        let backend = s.instance.as_ref().map(|i| i.backend.to_uppercase());
        [
            Some(conversion.join(" to ")).filter(|c| !c.is_empty()),
            backend,
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
    };
    let cmd = |action: &str| format!("{}/cmd/{action}", ctx.base);
    let (toggle_action, toggle_label) = if p.active {
        ("pause", "Pause")
    } else {
        ("play", "Play")
    };
    html! {
        div #action.action.dim[!p.active] sse-swap="action" hx-swap=(SWAP) {
            div.track {
                @if let Some(hash) = &np.cover_hash {
                    label.cover {
                        input.visually-hidden type="checkbox" aria-label="Enlarge cover";
                        img src=(format!("{}/cover?h={hash}", ctx.base)) alt="Cover art";
                    }
                } @else {
                    div.cover.cover-empty aria-hidden="true" { (icons::note()) }
                }
                div.track-text {
                    span.label { (label) }
                    @if let Some(t) = &np.title {
                        p.track-title { (t) }
                    } @else {
                        p.track-title.missing { "No track information" }
                    }
                    @if !artist_album.is_empty() {
                        p.track-sub { (artist_album.join(" · ")) }
                    }
                    @if !format_line.is_empty() {
                        p.track-format { (format_line) }
                    }
                }
            }
            div.controls {
                button.round type="button" aria-label="Previous track" hx-post=(cmd("prev")) hx-swap="none" disabled[p.controls_disabled] { (icons::previous()) }
                button.round.primary type="button" aria-label=(toggle_label) hx-post=(cmd(toggle_action)) hx-swap="none" disabled[p.controls_disabled] {
                    @if p.active { (icons::pause()) } @else { (icons::play()) }
                }
                button.round type="button" aria-label="Next track" hx-post=(cmd("next")) hx-swap="none" disabled[p.controls_disabled] { (icons::next()) }
                button.round.secondary type="button" aria-label="Stop" hx-post=(cmd("stop")) hx-swap="none" disabled[p.controls_disabled] { (icons::stop()) }
            }
        }
    }
}

fn status(s: &Snapshot) -> Html {
    let p = present(s);
    html! {
        div #status.status-box role="status" data-accent=(p.accent.as_str()) sse-swap="status" hx-swap=(SWAP) {
            span.dot {}
            div {
                p.status-head { (p.head) }
                @if !p.body.is_empty() {
                    p.status-body { (p.body) }
                }
            }
        }
    }
}

/// "10 min", "30 s".
pub(super) fn span_text(secs: u64) -> String {
    if secs >= 60 {
        format!("{} min", secs / 60)
    } else {
        format!("{secs} s")
    }
}

fn window_text(secs: u64) -> String {
    format!("Last {}", span_text(secs))
}

fn stats_label(ctx: &Ctx, s: &Snapshot) -> Html {
    let active = present(s).active;
    let text = match (active, s.last_stats) {
        (true, Some(t)) => format!(
            "{} · updated {}",
            window_text(s.history_window_secs),
            timefmt::relative(t, s.at, &ctx.tz)
        ),
        (true, None) => window_text(s.history_window_secs),
        (false, Some(t)) => format!("Last known, at {}", timefmt::moment(t, s.at, &ctx.tz)),
        (false, None) => "No statistics yet".to_string(),
    };
    html! {
        span #stats-label.window-label sse-swap="stats-label" hx-swap=(SWAP) { (text) }
    }
}

struct Tile {
    label: &'static str,
    value: String,
    unit: &'static str,
    warn: bool,
}

/// Sync error and sync window are already averages over hundreds of
/// measurements, so they show the latest window, as the plot and the health
/// verdict do. The rest show the smoothed figures.
fn tiles(ctx: &Ctx, f: &Figures, sm: &Smoothed) -> Vec<Tile> {
    let t = &ctx.thresholds;
    let tile = |label, value: Option<String>, unit, warn| {
        value.map(|value| Tile {
            label,
            value,
            unit,
            warn,
        })
    };
    let range =
        |lo: Option<f64>, hi: Option<f64>| lo.zip(hi).map(|(lo, hi)| num::range(lo, hi, 1.0, 0));
    [
        tile(
            "Sync error",
            f.avg_sync_error_ms.map(|v| num::fixed(v, 1)),
            "ms",
            f.avg_sync_error_ms
                .is_some_and(|v| v.abs() > t.sync_error_ms_warn),
        ),
        tile(
            "Sync window",
            f.sync_window_ms.map(|v| num::fixed(v, 1)),
            "ms",
            false,
        ),
        tile(
            "Net corrections",
            sm.net_correction_ppm.map(|v| num::fixed(v, 0)),
            "ppm",
            false,
        ),
        tile(
            "All corrections",
            sm.all_correction_ppm.map(|v| num::fixed(v, 0)),
            "ppm",
            false,
        ),
        tile(
            "Min DAC queue",
            sm.min_dac_queue_ms.map(|v| num::fixed(v, 0)),
            "ms",
            sm.min_dac_queue_ms
                .is_some_and(|v| v < t.min_dac_queue_ms_warn),
        ),
        tile(
            "Buffer",
            range(sm.min_buffer_packets, sm.max_buffer_packets),
            "packets",
            false,
        ),
        sm.min_ap2_buffer_bytes
            .zip(sm.max_ap2_buffer_bytes)
            .map(|(lo, hi)| {
                let (value, unit) = num::bytes(lo, hi);
                Tile {
                    label: "AP2 buffer",
                    value,
                    unit,
                    warn: false,
                }
            }),
        tile(
            "Output rate",
            sm.output_fps_raw.map(|v| num::fixed(v, 1)),
            "fps",
            false,
        ),
        tile(
            "Corrected rate",
            sm.output_fps_corrected.map(|v| num::fixed(v, 1)),
            "fps",
            false,
        ),
        tile(
            "Received rate",
            sm.received_fps.map(|v| num::fixed(v, 0)),
            "fps",
            false,
        ),
        tile(
            "Input bitrate",
            sm.input_kbit_s.map(|v| num::fixed(v, 0)),
            "kbit/s",
            false,
        ),
        tile(
            "Silence",
            sm.silence_fraction.map(|v| num::fixed(v * 100.0, 1)),
            "%",
            false,
        ),
    ]
    .into_iter()
    .flatten()
    .collect()
}

enum Tone {
    Good,
    Warn,
    Plain,
}

fn chips(ctx: &Ctx, s: &Snapshot) -> Vec<(String, Tone)> {
    let mut chips = vec![];
    if let Some(c) = &s.clock_status {
        chips.push(if c == "ok" {
            ("Clock ok".to_string(), Tone::Good)
        } else {
            (format!("Clock {}", c.replace('_', " ")), Tone::Warn)
        });
    }
    if let Some(d) = s.device_state {
        let backend = s
            .instance
            .as_ref()
            .map_or("Output".to_string(), |i| i.backend.to_uppercase());
        let state = match d {
            DeviceState::Playing => "playing",
            DeviceState::Connected => "connected",
            DeviceState::Disconnected => "disconnected",
            DeviceState::Busy => "busy",
        };
        let tone = match d {
            DeviceState::Playing => Tone::Good,
            DeviceState::Busy => Tone::Warn,
            _ => Tone::Plain,
        };
        chips.push((format!("{backend} {state}"), tone));
    }
    if let Some(f) = &s.figures {
        let faults = [
            ("Missing packets", f.faults.missing_packets),
            ("Resyncs", f.faults.resyncs),
            ("Late drops", f.faults.late_frame_drops),
            ("Underruns", f.faults.output_breaks),
        ];
        for (label, n) in faults {
            if let Some(n) = n {
                chips.push((
                    format!("{label} {n}"),
                    if n > 0 { Tone::Warn } else { Tone::Plain },
                ));
            }
        }
        let total = s.history_faults;
        let s_ = if total == 1 { "" } else { "s" };
        chips.push((
            format!(
                "{total} dropout{s_} in {}",
                span_text(s.history_window_secs)
            ),
            if total > 0 { Tone::Warn } else { Tone::Plain },
        ));
    }
    if let Some(i) = &s.instance {
        chips.push((
            format!(
                "Up since {}",
                timefmt::moment(i.start_time as f64, s.at, &ctx.tz)
            ),
            Tone::Plain,
        ));
        chips.push((format!("Version {}", i.version), Tone::Plain));
    }
    chips
}

fn stats(ctx: &Ctx, s: &Snapshot) -> Html {
    let p = present(s);
    let dim = !p.active;
    html! {
        div #stats.stats.dim[dim] data-accent=(p.accent.as_str()) sse-swap="stats" hx-swap=(SWAP) {
            (plot::plot(&s.history, s.history_window_secs))
            @if let (Some(f), Some(sm)) = (&s.figures, &s.smoothed) {
                div.figures {
                    @for t in tiles(ctx, f, sm) {
                        div.figure {
                            span.label { (t.label) }
                            span.value.warn[t.warn] {
                                (t.value) " " span.unit { (t.unit) }
                            }
                        }
                    }
                }
            }
            @let chips = chips(ctx, s);
            @if !chips.is_empty() {
                div.chips {
                    @for (text, tone) in chips {
                        span.chip.good[matches!(tone, Tone::Good)].warn[matches!(tone, Tone::Warn)] { (text) }
                    }
                }
            }
        }
    }
}

fn events(ctx: &Ctx, s: &Snapshot) -> Html {
    html! {
        div #events.events sse-swap="events" hx-swap=(SWAP) {
            @if s.events.is_empty() {
                p.empty { "No events yet." }
            }
            @for e in &s.events {
                div.event data-severity=(match e.severity { Severity::Ok => "ok", Severity::Info => "info", Severity::Warn => "warn", Severity::Error => "error" }) {
                    span.dot {}
                    div.event-text {
                        span.event-title { (e.title) }
                        @if !e.detail.is_empty() {
                            span.event-detail { (e.detail) }
                        }
                    }
                    span.event-time { (timefmt::event_time(e.ts as f64, s.at, &ctx.tz)) }
                }
            }
        }
    }
}
