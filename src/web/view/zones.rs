//! The page's zones. Each renders to one element whose id is the zone name,
//! which is also its SSE event name, so a push replaces it in place.

use maud::{Html, html};

use super::{Ctx, icons, num, plot, present, timefmt};
use crate::engine::events::Severity;
use crate::engine::smooth::Smoothed;
use crate::engine::window::Figures;
use crate::snapshot::Snapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Zone {
    Title,
    Action,
    Stats,
    Events,
}

impl Zone {
    pub const ALL: [Zone; 4] = [Zone::Title, Zone::Action, Zone::Stats, Zone::Events];

    /// Element id and SSE event name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Action => "action",
            Self::Stats => "stats",
            Self::Events => "events",
        }
    }
}

/// No settle delay: htmx starts listening on a swapped-in zone only once it
/// has settled, 20 ms later by default, and an update arriving before that is
/// lost.
const SWAP: &str = "outerHTML settle:0ms";

pub fn render(zone: Zone, ctx: &Ctx, s: &Snapshot) -> Html {
    match zone {
        Zone::Title => title(ctx, s),
        Zone::Action => action(ctx, s),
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
            div.pill role="status" {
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
                    @if let Some(a) = &np.artist {
                        p.track-sub { (a) }
                    }
                    @if let Some(a) = &np.album {
                        p.track-sub { (a) }
                    }
                    @if let Some(f) = &np.source_format {
                        p.track-format { (f) }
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

/// "10 min", "30 s".
pub(super) fn span_text(secs: u64) -> String {
    if secs >= 60 {
        format!("{} min", secs / 60)
    } else {
        format!("{secs} s")
    }
}

struct Tile<'a> {
    label: &'static str,
    /// Blank when `None`.
    value: Option<String>,
    unit: &'a str,
    warn: bool,
}

/// Always the same tiles, so that none appears or goes as statistics do.
///
/// Sync error is already an average over hundreds of measurements, so it shows
/// the latest window, as the plot and the health verdict do. The rest show the
/// smoothed figures. The output format is e.g. "S32_LE 48 kHz", shown as value
/// and unit.
fn tiles<'a>(
    ctx: &Ctx,
    f: &Figures,
    sm: &Smoothed,
    output_format: Option<&'a str>,
) -> [Tile<'a>; 6] {
    let t = &ctx.thresholds;
    let tile = |label, value, unit, warn| Tile {
        label,
        value,
        unit,
        warn,
    };
    let input_kbit_s = sm
        .min_input_kbit_s
        .zip(sm.max_input_kbit_s)
        .map(|(lo, hi)| num::range(lo, hi, 1.0, 0));
    let (format, rate) = output_format
        .map(|of| of.split_once(' ').unwrap_or((of, "")))
        .unzip();
    [
        // Input
        tile("Input bitrate", input_kbit_s, "kbit/s", false),
        tile(
            "Min buffer",
            sm.min_buffer_ms.map(|v| num::fixed(v, 0)),
            "ms",
            false,
        ),
        // Processing
        tile(
            "Sync error",
            f.sync_error_ms.map(|v| num::fixed(v, 1)),
            "ms",
            f.sync_error_ms
                .is_some_and(|v| v.abs() > t.sync_error_ms_warn),
        ),
        tile(
            "Corrections",
            sm.corrections_ppm.map(|v| num::fixed(v, 0)),
            "ppm",
            false,
        ),
        // Output
        tile(
            "Min DAC queue",
            sm.min_dac_queue_ms.map(|v| num::fixed(v, 0)),
            "ms",
            sm.min_dac_queue_ms
                .is_some_and(|v| v < t.min_dac_queue_ms_warn),
        ),
        tile(
            "DAC format",
            format.map(str::to_string),
            rate.unwrap_or_default(),
            false,
        ),
    ]
}

/// The fault counters, always all of them.
fn chips(f: &Figures, s: &Snapshot) -> Html {
    let total = s.history_faults;
    let s_ = if total == 1 { "" } else { "s" };
    html! {
        div.chips {
            @for (label, n) in [
                ("Missing packets", f.faults.missing_packets),
                ("Resyncs", f.faults.resyncs),
                ("Underruns", f.faults.underruns),
            ] {
                span.chip.warn[n.is_some_and(|n| n > 0)] {
                    (label) " "
                    // An invisible digit keeps the chip's width.
                    @if let Some(n) = n { (n) } @else { span.blank { "0" } }
                }
            }
            span.chip.warn[total > 0] {
                (total) " dropout" (s_) " in " (span_text(s.history_window_secs))
            }
        }
    }
}

/// The same layout with or without statistics. Without, the plot is empty and
/// the values are blank.
fn stats(ctx: &Ctx, s: &Snapshot) -> Html {
    let p = present(s);
    let dim = !p.active;
    let f = s.figures.clone().unwrap_or_default();
    let sm = s.smoothed.clone().unwrap_or_default();
    // Retained by the broker, so it can outlast the statistics.
    let output_format = s
        .figures
        .as_ref()
        .and(s.now_playing.output_format.as_deref());
    html! {
        div #stats.stats.dim[dim] data-accent=(p.accent.as_str()) sse-swap="stats" hx-swap=(SWAP) {
            (plot::plot(&s.history, s.history_window_secs, s.at))
            div.figures {
                @for t in tiles(ctx, &f, &sm, output_format) {
                    div.figure {
                        span.label { (t.label) }
                        span.value.warn[t.warn] {
                            // The space keeps the line's height.
                            @if let Some(value) = &t.value {
                                (value) " " span.unit { (t.unit) }
                            } @else { "\u{a0}" }
                        }
                    }
                }
            }
            (chips(&f, s))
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
