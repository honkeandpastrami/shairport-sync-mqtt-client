//! Payloads published by Shairport Sync, as defined in docs/MQTT-RECEIVER.md
//! (§2–§4) and the parsed metadata topics of the fork's MQTT.md.

use serde::{Deserialize, Serialize};

/// The only data model version this service understands (§4.1, §4.4).
pub const DATA_MODEL_VERSION: u32 = 1;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum PayloadError {
    #[error("not UTF-8")]
    NotUtf8,
    #[error("unexpected value {0:?}")]
    UnexpectedValue(String),
    #[error("malformed: {0}")]
    Malformed(String),
    #[error("unsupported data model version {0}")]
    UnsupportedVersion(u32),
}

fn text(payload: &[u8]) -> Result<&str, PayloadError> {
    std::str::from_utf8(payload).map_err(|_| PayloadError::NotUtf8)
}

/// Text payload; an empty payload (a deleted retained value) is `None`.
pub fn optional_text(payload: &[u8]) -> Result<Option<String>, PayloadError> {
    let t = text(payload)?;
    Ok((!t.is_empty()).then(|| t.to_owned()))
}

/// `1` or `0` (`active`, `playing`).
pub fn flag(payload: &[u8]) -> Result<bool, PayloadError> {
    match text(payload)? {
        "1" => Ok(true),
        "0" => Ok(false),
        other => Err(PayloadError::UnexpectedValue(other.into())),
    }
}

/// `<topic>/status` (§3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Online,
    Offline,
    Lost,
}

impl Status {
    pub fn parse(payload: &[u8]) -> Result<Self, PayloadError> {
        match text(payload)? {
            "online" => Ok(Self::Online),
            "offline" => Ok(Self::Offline),
            "lost" => Ok(Self::Lost),
            other => Err(PayloadError::UnexpectedValue(other.into())),
        }
    }
}

/// `<topic>/instance` (§4.1).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Instance {
    pub v: u32,
    pub instance: String,
    pub pid: u64,
    pub start_time: u64,
    pub version: String,
    pub backend: String,
    /// Not published yet (see the spec's known gaps); preferred over the
    /// configured value once it is.
    #[serde(default)]
    pub stats_interval: Option<f64>,
}

impl Instance {
    pub fn parse(payload: &[u8]) -> Result<Self, PayloadError> {
        let i: Self = parse_versioned_json(payload)?;
        if i.v != DATA_MODEL_VERSION {
            return Err(PayloadError::UnsupportedVersion(i.v));
        }
        Ok(i)
    }
}

/// Reads JSON, reporting an unknown `v` before any other mismatch, so that
/// a future data model is reported as such rather than as malformed.
fn parse_versioned_json<T: serde::de::DeserializeOwned>(payload: &[u8]) -> Result<T, PayloadError> {
    #[derive(Deserialize)]
    struct Version {
        v: u32,
    }
    match serde_json::from_slice::<Version>(payload) {
        Ok(Version { v }) if v != DATA_MODEL_VERSION => {
            return Err(PayloadError::UnsupportedVersion(v));
        }
        _ => {}
    }
    serde_json::from_slice(payload).map_err(|e| PayloadError::Malformed(e.to_string()))
}

/// Stream type of a session source (§4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StreamType {
    /// AirPlay 1.
    Classic,
    /// AirPlay 2 realtime.
    Realtime,
    /// AirPlay 2 buffered.
    Buffered,
}

impl StreamType {
    /// e.g. "AirPlay 2 Buffered".
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "AirPlay 1",
            Self::Realtime => "AirPlay 2 Realtime",
            Self::Buffered => "AirPlay 2 Buffered",
        }
    }
}

/// `<topic>/session_source`: `<session>/<stream type>/<codec>/<rate>/<format>/<channels>`.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionSource {
    pub session: String,
    pub stream_type: StreamType,
    pub codec: String,
    pub rate: u32,
    pub format: String,
    pub channels: String,
}

impl SessionSource {
    pub fn parse(payload: &[u8]) -> Result<Self, PayloadError> {
        let t = text(payload)?;
        let malformed = || PayloadError::Malformed(format!("session_source {t:?}"));
        let f: Vec<&str> = t.split('/').collect();
        let [session, stream_type, codec, rate, format, channels] = f[..] else {
            return Err(malformed());
        };
        let stream_type = match stream_type {
            "Classic" => StreamType::Classic,
            "Realtime" => StreamType::Realtime,
            "Buffered" => StreamType::Buffered,
            _ => return Err(malformed()),
        };
        let rate = rate.parse().ok().filter(|r| *r > 0).ok_or_else(malformed)?;
        if session.is_empty() {
            return Err(malformed());
        }
        Ok(Self {
            session: session.into(),
            stream_type,
            codec: codec.into(),
            rate,
            format: format.into(),
            channels: channels.into(),
        })
    }

    /// e.g. "AAC 48 kHz".
    pub fn describe(&self) -> String {
        format!("{} {}", self.codec, khz(self.rate))
    }
}

/// `<topic>/session_output`: `<session>/<rate>/<format>/<channels>`.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionOutput {
    pub session: String,
    pub rate: u32,
    pub format: String,
    pub channels: String,
}

impl SessionOutput {
    pub fn parse(payload: &[u8]) -> Result<Self, PayloadError> {
        let t = text(payload)?;
        let malformed = || PayloadError::Malformed(format!("session_output {t:?}"));
        let f: Vec<&str> = t.split('/').collect();
        let [session, rate, format, channels] = f[..] else {
            return Err(malformed());
        };
        let rate = rate.parse().ok().filter(|r| *r > 0).ok_or_else(malformed)?;
        if session.is_empty() {
            return Err(malformed());
        }
        Ok(Self {
            session: session.into(),
            rate,
            format: format.into(),
            channels: channels.into(),
        })
    }

    /// e.g. "S32_LE 48 kHz".
    pub fn describe(&self) -> String {
        format!("{} {}", self.format, khz(self.rate))
    }
}

/// 44100 → "44.1 kHz", 48000 → "48 kHz".
fn khz(rate: u32) -> String {
    let tenths = (rate + 50) / 100;
    if tenths.is_multiple_of(10) {
        format!("{} kHz", tenths / 10)
    } else {
        format!("{}.{} kHz", tenths / 10, tenths % 10)
    }
}

/// `<topic>/clock_status` (§4.3). Only `ok` means usable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockStatus(pub String);

impl ClockStatus {
    pub fn is_ok(&self) -> bool {
        self.0 == "ok"
    }

    /// e.g. "not ready" for `not_ready`.
    pub fn describe(&self) -> String {
        self.0.replace('_', " ")
    }
}

/// `<topic>/device_state` (§4.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceState {
    Playing,
    Connected,
    Disconnected,
    Busy,
}

impl DeviceState {
    pub fn parse(payload: &[u8]) -> Result<Option<Self>, PayloadError> {
        match text(payload)? {
            "" => Ok(None),
            "playing" => Ok(Some(Self::Playing)),
            "connected" => Ok(Some(Self::Connected)),
            "disconnected" => Ok(Some(Self::Disconnected)),
            "busy" => Ok(Some(Self::Busy)),
            other => Err(PayloadError::UnexpectedValue(other.into())),
        }
    }
}

/// `<topic>/volume`: `airplay_volume,volume,lowest_volume,highest_volume`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Volume {
    /// 0.0 down to -30.0; -144.0 means mute.
    pub airplay: f64,
}

impl Volume {
    pub fn parse(payload: &[u8]) -> Result<Option<Self>, PayloadError> {
        let t = text(payload)?;
        if t.is_empty() {
            return Ok(None);
        }
        let airplay = t
            .split(',')
            .next()
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .ok_or_else(|| PayloadError::Malformed(format!("volume {t:?}")))?;
        Ok(Some(Self { airplay }))
    }

    pub fn is_muted(&self) -> bool {
        self.airplay <= -144.0
    }
}

/// `<topic>/stats` (§4.4). Every field is present; any can be null except
/// the envelope.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Stats {
    pub v: u32,
    pub session: String,
    pub seq: u64,
    pub t_us: u64,
    pub input: StatsInput,
    pub processing: StatsProcessing,
    pub output: StatsOutput,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StatsInput {
    pub rx_frames: Option<u64>,
    pub rx_bytes: Option<u64>,
    pub missing_packets: Option<u64>,
    pub late_packets: Option<u64>,
    pub too_late_packets: Option<u64>,
    pub resend_requests: Option<u64>,
    pub buffer_packets: Option<i64>,
    pub ap2_buffer_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StatsProcessing {
    pub sync_samples: Option<u64>,
    pub sync_error_sum: Option<i64>,
    pub sync_window_sum_us: Option<i64>,
    pub frames_inserted: Option<u64>,
    pub frames_deleted: Option<u64>,
    pub resyncs: Option<u64>,
    pub late_frame_drops: Option<u64>,
    pub silence_frames: Option<u64>,
    pub sync_error_frames: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StatsOutput {
    pub frames_sent: Option<u64>,
    pub dac_frames: Option<u64>,
    pub dac_raw_us: Option<u64>,
    pub dac_corrected_us: Option<u64>,
    pub output_breaks: Option<u64>,
    pub dac_queue_frames: Option<u64>,
}

impl Stats {
    pub fn parse(payload: &[u8]) -> Result<Self, PayloadError> {
        let s: Self = parse_versioned_json(payload)?;
        if s.v != DATA_MODEL_VERSION {
            return Err(PayloadError::UnsupportedVersion(s.v));
        }
        Ok(s)
    }
}

/// Fixtures: the examples in MQTT-RECEIVER.md.
#[cfg(test)]
pub mod fixtures {
    pub const INSTANCE: &str = r#"{"v":1,"instance":"9f1c2a7be04d5531","pid":1234,"start_time":1766059200,"version":"5.8.3-dev-...","backend":"alsa"}"#;
    pub const SESSION_SOURCE_CLASSIC: &str = "9f1c2a7be04d5531/Classic/ALAC/44100/S16_LE/2";
    pub const SESSION_SOURCE_BUFFERED: &str = "3b8e01d4c2a97f60/Buffered/AAC/48000/F24/5.1";
    pub const SESSION_OUTPUT: &str = "9f1c2a7be04d5531/44100/S32_LE/2";
    pub const STATS: &str = r#"{"v":1,"session":"9f1c2a7be04d5531","seq":1530,"t_us":81234567890,
 "input":{"rx_frames":3087000,"rx_bytes":12348000,"missing_packets":2,"late_packets":0,"too_late_packets":0,"resend_requests":3,"buffer_packets":220,"ap2_buffer_bytes":null},
 "processing":{"sync_samples":8771,"sync_error_sum":-2311,"sync_window_sum_us":3508400,"frames_inserted":12,"frames_deleted":31,"resyncs":0,"late_frame_drops":0,"silence_frames":3520,"sync_error_frames":-1},
 "output":{"frames_sent":3090520,"dac_frames":3084960,"dac_raw_us":81234560012,"dac_corrected_us":81234571034,"output_breaks":0,"dac_queue_frames":5560}}"#;
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;

    #[test]
    fn instance_example_parses() {
        let i = Instance::parse(INSTANCE.as_bytes()).unwrap();
        assert_eq!(i.instance, "9f1c2a7be04d5531");
        assert_eq!(i.pid, 1234);
        assert_eq!(i.start_time, 1766059200);
        assert_eq!(i.backend, "alsa");
        assert_eq!(i.stats_interval, None);
    }

    #[test]
    fn instance_with_stats_interval() {
        let p = INSTANCE.replace(r#""backend""#, r#""stats_interval":1.5,"backend""#);
        assert_eq!(
            Instance::parse(p.as_bytes()).unwrap().stats_interval,
            Some(1.5)
        );
    }

    #[test]
    fn unknown_version_is_rejected() {
        let p = INSTANCE.replace(r#""v":1"#, r#""v":2"#);
        assert_eq!(
            Instance::parse(p.as_bytes()),
            Err(PayloadError::UnsupportedVersion(2))
        );
        let p = STATS.replace(r#""v":1"#, r#""v":7"#);
        assert_eq!(
            Stats::parse(p.as_bytes()),
            Err(PayloadError::UnsupportedVersion(7))
        );
        // Reported as a version problem even if the rest no longer matches.
        assert_eq!(
            Stats::parse(br#"{"v":2}"#),
            Err(PayloadError::UnsupportedVersion(2))
        );
    }

    #[test]
    fn malformed_json_is_an_error() {
        assert!(matches!(
            Instance::parse(b"{"),
            Err(PayloadError::Malformed(_))
        ));
        assert!(matches!(
            Stats::parse(br#"{"v":1}"#),
            Err(PayloadError::Malformed(_))
        ));
        assert!(matches!(
            Stats::parse(b"\xff"),
            Err(PayloadError::Malformed(_))
        ));
    }

    #[test]
    fn stats_example_parses() {
        let s = Stats::parse(STATS.as_bytes()).unwrap();
        assert_eq!(s.session, "9f1c2a7be04d5531");
        assert_eq!(s.seq, 1530);
        assert_eq!(s.input.missing_packets, Some(2));
        assert_eq!(s.input.ap2_buffer_bytes, None);
        assert_eq!(s.processing.sync_error_sum, Some(-2311));
        assert_eq!(s.output.dac_queue_frames, Some(5560));
    }

    #[test]
    fn stats_envelope_is_never_null() {
        let p = STATS.replace(r#""seq":1530"#, r#""seq":null"#);
        assert!(matches!(
            Stats::parse(p.as_bytes()),
            Err(PayloadError::Malformed(_))
        ));
    }

    #[test]
    fn session_descriptions_parse() {
        let s = SessionSource::parse(SESSION_SOURCE_CLASSIC.as_bytes()).unwrap();
        assert_eq!(s.stream_type, StreamType::Classic);
        assert_eq!(s.rate, 44100);
        assert_eq!(s.describe(), "ALAC 44.1 kHz");
        let b = SessionSource::parse(SESSION_SOURCE_BUFFERED.as_bytes()).unwrap();
        assert_eq!(b.stream_type, StreamType::Buffered);
        assert_eq!(b.channels, "5.1");
        assert_eq!(b.describe(), "AAC 48 kHz");
        let o = SessionOutput::parse(SESSION_OUTPUT.as_bytes()).unwrap();
        assert_eq!(o.rate, 44100);
        assert_eq!(o.describe(), "S32_LE 44.1 kHz");
    }

    #[test]
    fn malformed_session_descriptions_are_rejected() {
        for p in [
            "",
            "a/Classic/ALAC/44100/S16_LE",
            "a/Other/ALAC/44100/S16_LE/2",
            "a/Classic/ALAC/x/S16_LE/2",
            "a/Classic/ALAC/0/S16_LE/2",
            "/Classic/ALAC/44100/S16_LE/2",
        ] {
            assert!(SessionSource::parse(p.as_bytes()).is_err(), "{p}");
        }
        for p in ["", "a/44100/S32_LE", "a/x/S32_LE/2"] {
            assert!(SessionOutput::parse(p.as_bytes()).is_err(), "{p}");
        }
    }

    #[test]
    fn khz_formatting() {
        assert_eq!(khz(44100), "44.1 kHz");
        assert_eq!(khz(48000), "48 kHz");
        assert_eq!(khz(88200), "88.2 kHz");
        assert_eq!(khz(96000), "96 kHz");
    }

    #[test]
    fn small_payloads() {
        assert_eq!(Status::parse(b"lost"), Ok(Status::Lost));
        assert!(Status::parse(b"gone").is_err());
        assert_eq!(flag(b"1"), Ok(true));
        assert!(flag(b"yes").is_err());
        assert_eq!(DeviceState::parse(b"busy"), Ok(Some(DeviceState::Busy)));
        assert_eq!(DeviceState::parse(b""), Ok(None));
        assert_eq!(optional_text(b""), Ok(None));
        assert!(ClockStatus("ok".into()).is_ok());
        assert_eq!(ClockStatus("not_ready".into()).describe(), "not ready");
    }

    #[test]
    fn volume() {
        let v = Volume::parse(b"-24.50,-30.00,-96.30,0.00")
            .unwrap()
            .unwrap();
        assert_eq!(v.airplay, -24.5);
        assert!(!v.is_muted());
        assert!(Volume::parse(b"-144.00,0,0,0").unwrap().unwrap().is_muted());
        assert_eq!(Volume::parse(b"").unwrap(), None);
        assert!(Volume::parse(b"x").is_err());
    }
}
