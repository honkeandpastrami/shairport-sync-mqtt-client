//! Payloads published by Shairport Sync, as defined in docs/MQTT-RECEIVER.md
//! (§2–§4) and docs/MQTT-SUMMARY.md, and its parsed metadata topics.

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
        describe_format(&self.codec, self.rate)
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
        describe_format(&self.format, self.rate)
    }
}

fn describe_format(name: &str, rate: u32) -> String {
    format!("{name} {}", khz(rate))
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

/// `<topic>/stream_type`. A classic-only build says `AirPlay`.
pub fn stream_type(payload: &[u8]) -> Result<Option<StreamType>, PayloadError> {
    Ok(match text(payload)? {
        "Classic" | "AirPlay" => Some(StreamType::Classic),
        "Realtime" => Some(StreamType::Realtime),
        "Buffered" => Some(StreamType::Buffered),
        _ => None,
    })
}

/// `<topic>/ssnc/sdsc`: `<codec>/<rate>/<format>/<channels>`, described as
/// e.g. "AAC 48 kHz". `None` when the player doesn't know the format.
pub fn source_format(payload: &[u8]) -> Result<Option<String>, PayloadError> {
    let f: Vec<&str> = text(payload)?.split('/').collect();
    Ok(match f[..] {
        [codec, rate, _, _] => rate.parse().ok().map(|r| describe_format(codec, r)),
        _ => None,
    })
}

/// `<topic>/ssnc/odsc`: `<rate>/<format>/<channels>`, described as e.g.
/// "S32_LE 48 kHz".
pub fn output_format(payload: &[u8]) -> Result<Option<String>, PayloadError> {
    let f: Vec<&str> = text(payload)?.split('/').collect();
    Ok(match f[..] {
        [rate, format, _] => rate.parse().ok().map(|r| describe_format(format, r)),
        _ => None,
    })
}

/// Splits a payload of exactly `N` items separated by `/`.
fn items<'a, const N: usize>(what: &str, payload: &'a [u8]) -> Result<[&'a str; N], PayloadError> {
    let t = text(payload)?;
    let v: Vec<&str> = t.split('/').collect();
    v.try_into()
        .map_err(|_| PayloadError::Malformed(format!("{what} {t:?}")))
}

fn number<T: std::str::FromStr>(s: &str) -> Result<T, PayloadError> {
    s.parse()
        .map_err(|_| PayloadError::UnexpectedValue(s.into()))
}

/// A finite decimal number.
fn decimal(s: &str) -> Result<f64, PayloadError> {
    number(s).and_then(|v: f64| {
        if v.is_finite() {
            Ok(v)
        } else {
            Err(PayloadError::UnexpectedValue(s.into()))
        }
    })
}

/// `<topic>/player_statistics` (MQTT-SUMMARY.md): figures the player has
/// already averaged over its reporting interval, and totals for the play
/// session.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerStatistics {
    pub sync_error_ms: Option<f64>,
    pub corrections_ppm: f64,
    /// Lowest in the interval.
    pub dac_queue_ms: Option<f64>,
    /// Lowest in the interval.
    pub input_buffer_ms: f64,
    pub underruns: u64,
    pub resyncs: u64,
}

impl PlayerStatistics {
    pub fn parse(payload: &[u8]) -> Result<Self, PayloadError> {
        // `n/a` has the separator in it.
        let t = text(payload)?.replace("n/a", "-");
        let [sync, corrections, queue, buffer, underruns, resyncs] =
            items("player_statistics", t.as_bytes())?;
        let known = |s: &str| (s != "-").then(|| decimal(s)).transpose();
        Ok(Self {
            sync_error_ms: known(sync)?,
            corrections_ppm: decimal(corrections)?,
            dac_queue_ms: known(queue)?,
            input_buffer_ms: decimal(buffer)?,
            underruns: number(underruns)?,
            resyncs: number(resyncs)?,
        })
    }
}

/// `<topic>/receiver_statistics` (MQTT-SUMMARY.md): totals for the play
/// session.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReceiverStatistics {
    pub missing: u64,
    pub too_late: u64,
    pub retries: u64,
}

impl ReceiverStatistics {
    pub fn parse(payload: &[u8]) -> Result<Self, PayloadError> {
        let [missing, too_late, retries] = items("receiver_statistics", payload)?;
        Ok(Self {
            missing: number(missing)?,
            too_late: number(too_late)?,
            retries: number(retries)?,
        })
    }
}

/// `<topic>/ssnc/abrt`: compressed audio received since the player last reset
/// the count. All zero on a reset.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct InputCount {
    pub bytes: u64,
    pub frames: u64,
    pub rate: u32,
}

impl InputCount {
    pub fn parse(payload: &[u8]) -> Result<Self, PayloadError> {
        let [bytes, frames, rate] = items("abrt", payload)?;
        Ok(Self {
            bytes: number(bytes)?,
            frames: number(frames)?,
            rate: number(rate)?,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
pub use tests::fixtures;
