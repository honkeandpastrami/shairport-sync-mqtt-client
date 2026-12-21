//! HTML for the page and its zones (spec §9.2). Every function here is a
//! pure function of the snapshot and the render context: the page has no
//! clocks or logic of its own.

mod icons;
pub mod num;
mod plot;
pub mod timefmt;
mod zones;

use jiff::tz::TimeZone;
use maud::{DOCTYPE, Html, html};

use crate::config;
use crate::engine::health::{Cause, Level};
use crate::engine::state::PlayerState;
use crate::snapshot::Snapshot;
pub use zones::{Zone, render as render_zone};

/// What rendering needs besides the snapshot.
#[derive(Debug, Clone)]
pub struct Ctx {
    /// URL prefix, e.g. "/airplay" or "".
    pub base: String,
    pub tz: TimeZone,
    pub thresholds: config::Health,
}

impl Ctx {
    /// URL of an embedded asset, versioned for long caching.
    pub fn asset(&self, name: &str) -> String {
        format!("{}/assets/{name}?v={}", self.base, crate::VERSION)
    }
}

/// Accent colour of a state, used by the pill, the status box, the plot and
/// the background glow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accent {
    Green,
    Amber,
    Red,
    Neutral,
}

impl Accent {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Green => "green",
            Self::Amber => "amber",
            Self::Red => "red",
            Self::Neutral => "neutral",
        }
    }
}

/// The state → presentation table.
pub struct Presentation {
    pub pill: &'static str,
    pub accent: Accent,
    pub head: String,
    pub body: String,
    /// Transport controls are disabled.
    pub controls_disabled: bool,
    /// Playback is in progress (pause button, "Now playing").
    pub active: bool,
}

pub fn present(s: &Snapshot) -> Presentation {
    let health = s.health.as_ref();
    let p = |pill, accent, head: &str, body: &str, disabled| Presentation {
        pill,
        accent,
        head: head.into(),
        body: body.into(),
        controls_disabled: disabled,
        active: false,
    };
    match s.state {
        PlayerState::Playing => {
            let (accent, head, body) = match health {
                Some(h) => {
                    let accent = match h.level {
                        Level::Clean => Accent::Green,
                        Level::Degraded => Accent::Amber,
                        Level::Faulty => Accent::Red,
                    };
                    (accent, h.reason.clone(), explain(s, h.cause))
                }
                None => (Accent::Green, "Playing".into(), String::new()),
            };
            Presentation {
                pill: "Playing",
                accent,
                head,
                body,
                controls_disabled: false,
                active: true,
            }
        }
        PlayerState::Stalled => Presentation {
            pill: "Stalled",
            accent: Accent::Amber,
            head: health.map_or_else(|| "No statistics".into(), |h| h.reason.clone()),
            body: String::new(),
            controls_disabled: false,
            active: true,
        },
        PlayerState::Idle => p("Idle", Accent::Neutral, "Ready", "Nothing playing.", false),
        PlayerState::Stopped => p(
            "Stopped",
            Accent::Neutral,
            "Stopped",
            "shairport-sync was stopped cleanly.",
            true,
        ),
        PlayerState::Down => p("Down", Accent::Red, "Connection lost", "", true),
        PlayerState::Unknown if s.broker_connected => p(
            "Unknown",
            Accent::Neutral,
            "Waiting for the player",
            "Connected to the MQTT broker, but no status from shairport-sync yet.",
            true,
        ),
        PlayerState::Unknown => p(
            "Unknown",
            Accent::Neutral,
            "Monitor not connected",
            "The monitor can't reach the MQTT broker.",
            true,
        ),
    }
}

/// The figure behind a health verdict while playing, if there is one.
/// Facts only: the head already names the problem.
fn explain(s: &Snapshot, cause: Cause) -> String {
    let f = s.figures.as_ref();
    match cause {
        Cause::ClockNotReady => {
            let status = s
                .clock_status
                .as_deref()
                .unwrap_or("unknown")
                .replace('_', " ");
            format!("The AirPlay 2 timing clock is \"{status}\".")
        }
        Cause::BufferLow => match f.and_then(|f| f.min_dac_queue_ms) {
            Some(ms) => format!(
                "The output device's buffer fell to {} ms.",
                num::fixed(ms, 0)
            ),
            None => String::new(),
        },
        Cause::SyncErrorHigh => match f.and_then(|f| f.avg_sync_error_ms) {
            Some(ms) => format!(
                "Playback is {} ms away from its target time.",
                num::fixed(ms.abs(), 1)
            ),
            None => String::new(),
        },
        Cause::Dropouts => match f {
            Some(f) if f.faults.total() > 0 => format!(
                "{} in the last {} s.",
                f.faults.kinds().join(", "),
                f.window_secs.round() as u64
            ),
            _ => "Audible faults in the latest statistics.".into(),
        },
        Cause::Clean => "No dropouts, resyncs or underruns right now.".into(),
        Cause::DeviceBusy
        | Cause::Muted
        | Cause::DeviceNotPlaying
        | Cause::ConnectionLost
        | Cause::Stalled => String::new(),
    }
}

/// The full page: every zone rendered inline, so the first paint is complete
/// without SSE.
/// htmx and its SSE extension from jsDelivr, pinned and checked with
/// Subresource Integrity: (URL, hash).
const HTMX: (&str, &str) = (
    "https://cdn.jsdelivr.net/npm/htmx.org@2.0.11/dist/htmx.min.js",
    "sha384-2OatzQy1H+Zd/IIrjr1TcuDGqLXeHhbooAyJY1KdQMKnr4LZ22k31GBLdYKHmVjg",
);
const HTMX_SSE: (&str, &str) = (
    "https://cdn.jsdelivr.net/npm/htmx-ext-sse@2.2.4/dist/sse.min.js",
    "sha384-A986SAtodyH8eg8x8irJnYUk7i9inVQqYigD6qZ9evobksGNIXfeFvDwLSHcp31N",
);

pub fn page(ctx: &Ctx, title: &str, zones: &[(Zone, String)]) -> Html {
    let zone = |z: Zone| {
        let html = zones
            .iter()
            .find(|(name, _)| *name == z)
            .map_or("", |(_, h)| h.as_str());
        // XSS-SAFETY: zone HTML was rendered by maud, which escapes content.
        Html::from_already_escaped(html.to_owned())
    };
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover";
                title { (title) }
                meta name="theme-color" content="#0d0e11";
                meta name="color-scheme" content="dark";
                meta name="apple-mobile-web-app-capable" content="yes";
                meta name="mobile-web-app-capable" content="yes";
                meta name="apple-mobile-web-app-status-bar-style" content="black-translucent";
                meta name="apple-mobile-web-app-title" content=(title);
                link rel="manifest" href=(format!("{}/manifest.webmanifest", ctx.base));
                link rel="icon" type="image/svg+xml" href=(ctx.asset("icon.svg"));
                link rel="apple-touch-icon" href=(ctx.asset("apple-touch-icon.png"));
                link rel="stylesheet" href=(ctx.asset("style.css"));
                script src=(HTMX.0) integrity=(HTMX.1) crossorigin="anonymous" defer {}
                script src=(HTMX_SSE.0) integrity=(HTMX_SSE.1) crossorigin="anonymous" defer {}
            }
            body hx-ext="sse" sse-connect=(format!("{}/sse", ctx.base)) {
                div.container {
                    (zone(Zone::Title))
                    div.zones {
                        section.card.action-card aria-label="Now playing and controls" {
                            (zone(Zone::Action))
                            (zone(Zone::Status))
                        }
                        // Folded at first. The zones inside are swapped, the
                        // <details> is not, so it stays as the user left it.
                        section.card.stats-card aria-label="Playback statistics" {
                            details.fold {
                                summary.card-head {
                                    h2 { "Sync error" }
                                    (zone(Zone::StatsLabel))
                                    span.chevron { (icons::chevron()) }
                                }
                                div.fold-body { (zone(Zone::Stats)) }
                            }
                        }
                        section.card.events-card aria-label="Recent events" {
                            details.fold {
                                summary.card-head {
                                    h2 { "Recent events" }
                                    span.chevron { (icons::chevron()) }
                                }
                                div.fold-body { (zone(Zone::Events)) }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
