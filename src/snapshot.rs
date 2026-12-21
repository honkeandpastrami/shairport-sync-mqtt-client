//! The snapshot: everything the web page, the CLI and the republisher show,
//! built by the engine after every input (spec §6.7). Never carries the
//! instance id, pid or session ids.

use std::sync::Arc;

use bytes::Bytes;
use serde::Serialize;

use crate::engine::events::Event;
use crate::engine::health::Health;
use crate::engine::history::Point;
use crate::engine::smooth::Smoothed;
use crate::engine::state::PlayerState;
use crate::engine::window::Figures;
use crate::model::{DeviceState, StreamType};

#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    /// When the snapshot was taken, Unix seconds.
    pub at: f64,
    pub player: String,
    pub state: PlayerState,
    /// `None` when there is no verdict (IDLE, STOPPED, UNKNOWN).
    pub health: Option<Health>,
    pub broker_connected: bool,
    pub now_playing: NowPlaying,
    /// Last known; kept while the player is down.
    pub instance: Option<InstanceInfo>,
    pub clock_status: Option<String>,
    pub device_state: Option<DeviceState>,
    /// The latest window; last known while not playing.
    pub figures: Option<Figures>,
    /// The figures the page's tiles show, smoothed over recent windows.
    pub smoothed: Option<Smoothed>,
    /// Audible faults over the history window.
    pub history_faults: u64,
    pub history_window_secs: u64,
    pub history: Vec<Point>,
    /// Newest first.
    pub events: Vec<Event>,
    /// Latest message from Shairport Sync, Unix seconds.
    pub last_seen: Option<f64>,
    /// Latest `stats` message, Unix seconds.
    pub last_stats: Option<f64>,
    /// The current cover, served at `/cover`.
    #[serde(skip)]
    pub cover: Option<Arc<Cover>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct NowPlaying {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub client_name: Option<String>,
    pub stream_type: Option<StreamType>,
    /// e.g. "AAC 48 kHz".
    pub source_format: Option<String>,
    /// e.g. "S32_LE 48 kHz".
    pub output_format: Option<String>,
    /// AirPlay volume, 0 down to -30 dB.
    pub volume: Option<f64>,
    pub muted: bool,
    /// Identifies the current cover for caching. Never displayed.
    pub cover_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstanceInfo {
    /// Unix seconds, by the player's clock.
    pub start_time: u64,
    pub version: String,
    pub backend: String,
}

#[derive(Debug, PartialEq)]
pub struct Cover {
    pub hash: String,
    pub content_type: &'static str,
    pub data: Bytes,
}

impl Cover {
    /// `None` unless the bytes are a JPEG or PNG image.
    pub fn new(data: Bytes) -> Option<Self> {
        let content_type = if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
            "image/jpeg"
        } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            "image/png"
        } else {
            return None;
        };
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        data.hash(&mut h);
        Some(Self {
            hash: format!("{:016x}", h.finish()),
            content_type,
            data,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_type_is_sniffed() {
        let jpeg = Cover::new(Bytes::from_static(b"\xFF\xD8\xFF\xE0rest")).unwrap();
        assert_eq!(jpeg.content_type, "image/jpeg");
        assert_eq!(jpeg.hash.len(), 16);
        let png = Cover::new(Bytes::from_static(b"\x89PNG\r\n\x1a\nrest")).unwrap();
        assert_eq!(png.content_type, "image/png");
        assert_ne!(png.hash, jpeg.hash);
        assert!(Cover::new(Bytes::from_static(b"GIF89a")).is_none());
    }
}
