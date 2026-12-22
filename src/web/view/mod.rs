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
use crate::engine::health::{Cause, Health, Level};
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

/// Accent colour of a state, used by the pill, the plot and the background
/// glow.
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
    /// The page's one status: the state, or what is wrong while playing. At
    /// most two words.
    pub pill: String,
    pub accent: Accent,
    /// Transport controls are disabled.
    pub controls_disabled: bool,
    /// Playback is in progress (pause button, "Now playing").
    pub active: bool,
}

pub fn present(s: &Snapshot) -> Presentation {
    let (pill, accent) = match s.state {
        PlayerState::Playing => match &s.health {
            Some(h) if h.level == Level::Degraded => (problem(h), Accent::Amber),
            Some(h) if h.level == Level::Faulty => (problem(h), Accent::Red),
            _ => ("Playing", Accent::Green),
        },
        PlayerState::Stalled => ("Stalled", Accent::Amber),
        PlayerState::Idle => ("Idle", Accent::Neutral),
        PlayerState::Stopped => ("Stopped", Accent::Neutral),
        PlayerState::Down => ("Down", Accent::Red),
        PlayerState::Unknown if s.broker_connected => ("Unknown", Accent::Neutral),
        PlayerState::Unknown => ("No broker", Accent::Neutral),
    };
    Presentation {
        pill: pill.to_string(),
        accent,
        controls_disabled: matches!(
            s.state,
            PlayerState::Down | PlayerState::Stopped | PlayerState::Unknown
        ),
        active: matches!(s.state, PlayerState::Playing | PlayerState::Stalled),
    }
}

/// A health problem in at most two words.
fn problem(h: &Health) -> &str {
    match h.cause {
        Cause::ClockNotReady => "Clock error",
        Cause::DeviceBusy => "Device busy",
        Cause::BufferLow => "Low buffer",
        Cause::SyncErrorHigh => "Sync error",
        Cause::DeviceNotPlaying => "No output",
        // Already short: "2 dropouts", "Muted".
        Cause::Dropouts | Cause::Muted | Cause::ConnectionLost | Cause::Stalled | Cause::Clean => {
            &h.reason
        }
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
                script src=(ctx.asset("connection.js")) defer {}
            }
            body hx-ext="sse" sse-connect=(format!("{}/sse", ctx.base)) {
                div.container {
                    (zone(Zone::Title))
                    div.zones {
                        section.card.action-card aria-label="Now playing and controls" {
                            (zone(Zone::Action))
                        }
                        // Folded at first. The zones inside are swapped, the
                        // <details> is not, so it stays as the user left it.
                        section.card.stats-card aria-label="Playback statistics" {
                            details.fold {
                                summary.card-head {
                                    h2 { "Statistics" }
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
                (unreachable(true))
            }
        }
    }
}

/// Covers the page while the server can't be reached.
fn unreachable(hidden: bool) -> Html {
    html! {
        div.unreachable role="alert" hidden[hidden] {
            span.pill data-accent="red" { span.dot {} "Server unreachable" }
        }
    }
}

/// The offline page. It is shown with no server to load anything from, so its
/// style and script are inline.
pub fn offline(title: &str) -> Html {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover";
                title { (title) }
                meta name="theme-color" content="#0d0e11";
                meta name="color-scheme" content="dark";
                // XSS-SAFETY: our own files, embedded at build time.
                style { (Html::from_already_escaped(include_str!("../../../assets/style.css").into())) }
            }
            body {
                (unreachable(false))
                script { (Html::from_already_escaped(include_str!("../../../assets/connection.js").into())) }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
