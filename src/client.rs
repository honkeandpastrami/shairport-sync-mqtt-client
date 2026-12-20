//! The CLI's client commands: talk to the running service over HTTP.

use std::io::IsTerminal;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use jiff::tz::TimeZone;
use serde::Deserialize;

use crate::web::view::{num, timefmt};

const TIMEOUT: Duration = Duration::from_secs(5);

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false)
        .build()
        .into()
}

fn endpoint(base: &str, path: &str) -> String {
    format!("{}{path}", base.trim_end_matches('/'))
}

/// `play`, `pause`, `next`, `prev`, `stop`.
pub fn command(base: &str, action: &str) -> Result<()> {
    let url = endpoint(base, &format!("/cmd/{action}"));
    let response = agent()
        .post(&url)
        .send_empty()
        .with_context(|| format!("cannot reach the service at {base}"))?;
    match response.status().as_u16() {
        204 => Ok(()),
        409 => bail!("the player is not available (down, stopped or unknown)"),
        code => bail!("{url} answered HTTP {code}"),
    }
}

#[derive(Deserialize)]
struct View {
    at: f64,
    player: String,
    state: String,
    health: Option<HealthView>,
    now_playing: NowPlayingView,
    instance: Option<InstanceView>,
    figures: Option<FiguresView>,
    history_faults: u64,
    history_window_secs: u64,
    events: Vec<EventView>,
    last_seen: Option<f64>,
}

#[derive(Deserialize)]
struct HealthView {
    level: String,
    reason: String,
}

#[derive(Deserialize)]
struct NowPlayingView {
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    client_name: Option<String>,
    source_format: Option<String>,
    output_format: Option<String>,
}

#[derive(Deserialize)]
struct InstanceView {
    version: String,
    backend: String,
}

#[derive(Deserialize)]
struct FiguresView {
    avg_sync_error_ms: Option<f64>,
    min_dac_queue_ms: Option<f64>,
    output_fps_raw: Option<f64>,
}

#[derive(Deserialize)]
struct EventView {
    ts: i64,
    severity: String,
    title: String,
    detail: String,
}

pub fn status(base: &str) -> Result<()> {
    let url = endpoint(base, "/api/snapshot");
    let mut response = agent()
        .get(&url)
        .call()
        .with_context(|| format!("cannot reach the service at {base}"))?;
    if response.status().as_u16() != 200 {
        bail!("{url} answered HTTP {}", response.status().as_u16());
    }
    let view: View = response
        .body_mut()
        .read_json()
        .with_context(|| format!("unexpected answer from {url}"))?;
    let color = std::io::stdout().is_terminal();
    print!("{}", summary(&view, &TimeZone::system(), color));
    Ok(())
}

/// ANSI colour for a state, health level or event severity.
fn paint(text: &str, key: &str, color: bool) -> String {
    if !color {
        return text.to_string();
    }
    let code = match key {
        "playing" | "clean" | "ok" => "32",
        "stalled" | "degraded" | "warn" => "33",
        "down" | "faulty" | "error" => "31",
        _ => "2",
    };
    format!("\x1b[{code}m{text}\x1b[0m")
}

fn summary(v: &View, tz: &TimeZone, color: bool) -> String {
    let mut out = String::new();
    let mut line = |label: &str, value: String| {
        if !value.is_empty() {
            out.push_str(&format!("{label:<11}{value}\n"));
        }
    };
    let mut state = v.state.clone();
    if let Some(first) = state.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    line(
        "Player",
        format!("{} — {}", v.player, paint(&state, &v.state, color)),
    );
    if let Some(h) = &v.health {
        line("Health", paint(&h.reason, &h.level, color));
    }
    let np = &v.now_playing;
    let track = [
        np.title.as_deref(),
        np.artist.as_deref(),
        np.album.as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    line("Track", track);
    line("Client", np.client_name.clone().unwrap_or_default());
    let conversion = [np.source_format.as_deref(), np.output_format.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" to ");
    line("Format", conversion);
    if let Some(f) = &v.figures {
        let parts: Vec<String> = [
            f.avg_sync_error_ms
                .map(|ms| format!("sync error {} ms", num::fixed(ms, 1))),
            f.min_dac_queue_ms
                .map(|ms| format!("min DAC queue {} ms", num::fixed(ms, 0))),
            f.output_fps_raw
                .map(|fps| format!("output {} fps", num::fixed(fps, 1))),
        ]
        .into_iter()
        .flatten()
        .collect();
        line("Figures", parts.join(", "));
        let mins = v.history_window_secs / 60;
        line(
            "Dropouts",
            format!("{} in the last {mins} min", v.history_faults),
        );
    }
    if let Some(i) = &v.instance {
        line("Version", format!("{} ({})", i.version, i.backend));
    }
    if let Some(seen) = v.last_seen {
        line(
            "Last seen",
            format!(
                "{} ({})",
                timefmt::moment(seen, v.at, tz),
                timefmt::relative(seen, v.at, tz)
            ),
        );
    }
    if !v.events.is_empty() {
        out.push_str("Events\n");
        for e in v.events.iter().take(5) {
            let time = timefmt::event_time(e.ts as f64, v.at, tz);
            let detail = if e.detail.is_empty() {
                String::new()
            } else {
                format!(" — {}", e.detail)
            };
            out.push_str(&format!(
                "  {} {time:<10} {}{detail}\n",
                paint("●", &e.severity, color),
                e.title
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_from_snapshot_json() {
        let json = r#"{"at":1797796620.0,"player":"Living room","state":"playing",
            "health":{"level":"clean","cause":"clean","reason":"Audio clean"},
            "now_playing":{"title":"Song","artist":"Artist","album":null,"client_name":"Test iPhone",
              "source_format":"AAC 48 kHz","output_format":"S32_LE 48 kHz"},
            "instance":{"start_time":1,"version":"5.8.3","backend":"alsa"},
            "figures":{"avg_sync_error_ms":0.42,"min_dac_queue_ms":116.2,"output_fps_raw":null},
            "history_faults":0,"history_window_secs":600,
            "events":[{"id":1,"ts":1797796000,"kind":"started_playing","severity":"ok","title":"Started playing","detail":"Test iPhone"}],
            "last_seen":1797796618.0}"#;
        let v: View = serde_json::from_str(json).unwrap();
        let tz = TimeZone::get("Europe/Madrid").unwrap();
        let s = summary(&v, &tz, false);
        assert!(s.contains("Player     Living room — Playing\n"), "{s}");
        assert!(s.contains("Health     Audio clean\n"));
        assert!(s.contains("Track      Song · Artist\n"));
        assert!(s.contains("Format     AAC 48 kHz to S32_LE 48 kHz\n"));
        assert!(s.contains("Figures    sync error 0.4 ms, min DAC queue 116 ms\n"));
        assert!(s.contains("Last seen  20:56 (2 s ago)\n"));
        assert!(
            s.contains("  ● 20:46      Started playing — Test iPhone\n"),
            "{s}"
        );
        assert!(!s.contains('\x1b'));
        assert!(summary(&v, &tz, true).contains("\x1b[32mPlaying\x1b[0m"));
    }

    #[test]
    fn unreachable_service_is_an_error() {
        let err = status("http://127.0.0.1:9").unwrap_err();
        assert!(err.to_string().contains("cannot reach"));
        assert!(command("http://127.0.0.1:9", "play").is_err());
    }
}
