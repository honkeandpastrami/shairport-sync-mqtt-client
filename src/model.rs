//! Payloads published by Shairport Sync, as defined in docs/player-topics.md.

use serde::Serialize;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum PayloadError {
    #[error("not UTF-8")]
    NotUtf8,
    #[error("unexpected value {0:?}")]
    UnexpectedValue(String),
    #[error("malformed: {0}")]
    Malformed(String),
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

/// `<topic>/status`. `offline` is a clean stop, a crash or a lost connection:
/// the player doesn't tell them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Online,
    Offline,
}

impl Status {
    pub fn parse(payload: &[u8]) -> Result<Self, PayloadError> {
        match text(payload)? {
            "online" => Ok(Self::Online),
            "offline" => Ok(Self::Offline),
            other => Err(PayloadError::UnexpectedValue(other.into())),
        }
    }
}

/// Stream type of the audio being played.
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

/// `<topic>/player_statistics` (player-topics.md): figures the player has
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

/// The part of `<topic>/receiver_statistics` (player-topics.md) used here: a
/// total for the play session.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReceiverStatistics {
    pub missing: u64,
}

impl ReceiverStatistics {
    pub fn parse(payload: &[u8]) -> Result<Self, PayloadError> {
        let [missing, _, _] = items("receiver_statistics", payload)?;
        Ok(Self {
            missing: number(missing)?,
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
