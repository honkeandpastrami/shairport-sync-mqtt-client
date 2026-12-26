//! Turns `<topic>/...` publishes into typed messages.

use bytes::Bytes;

use crate::model::{
    self, ClockStatus, DeviceState, InputCount, Instance, PayloadError, PlayerStatistics,
    ReceiverStatistics, SessionOutput, SessionSource, Stats, Status, StreamType, Volume,
};

#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    Status(Status),
    Instance(Instance),
    Active(bool),
    Playing(bool),
    SessionSource(SessionSource),
    SessionOutput(SessionOutput),
    ClockStatus(Option<ClockStatus>),
    DeviceState(Option<DeviceState>),
    Stats(Box<Stats>),
    PlayerStatistics(PlayerStatistics),
    ReceiverStatistics(ReceiverStatistics),
    /// A play session begins, so its totals start from 0.
    PlayStart,
    StreamType(Option<StreamType>),
    /// Described, e.g. "AAC 48 kHz".
    SourceFormat(Option<String>),
    /// Described, e.g. "S32_LE 48 kHz".
    OutputFormat(Option<String>),
    InputCount(InputCount),
    Title(Option<String>),
    Artist(Option<String>),
    Album(Option<String>),
    ClientName(Option<String>),
    Volume(Option<Volume>),
    /// Empty when the cover was cleared.
    Cover(Bytes),
}

#[derive(Debug, thiserror::Error, PartialEq)]
#[error("{topic}: {error}")]
pub struct ParseError {
    pub topic: String,
    pub error: PayloadError,
}

/// Parses a publish on `topic`. `Ok(None)` for topics outside `<base>/` or
/// not used by this service (including `<base>/remote`, which carries this
/// service's own commands).
pub fn parse(base: &str, topic: &str, payload: &Bytes) -> Result<Option<Msg>, ParseError> {
    let Some(sub) = topic.strip_prefix(base).and_then(|t| t.strip_prefix('/')) else {
        return Ok(None);
    };
    let p = &payload[..];
    let msg = match sub {
        "status" => Status::parse(p).map(Msg::Status),
        "instance" => Instance::parse(p).map(Msg::Instance),
        "active" => model::flag(p).map(Msg::Active),
        "playing" => model::flag(p).map(Msg::Playing),
        "session_source" => SessionSource::parse(p).map(Msg::SessionSource),
        "session_output" => SessionOutput::parse(p).map(Msg::SessionOutput),
        "clock_status" => model::optional_text(p).map(|t| Msg::ClockStatus(t.map(ClockStatus))),
        "device_state" => DeviceState::parse(p).map(Msg::DeviceState),
        "stats" => Stats::parse(p).map(|s| Msg::Stats(Box::new(s))),
        "player_statistics" => PlayerStatistics::parse(p).map(Msg::PlayerStatistics),
        "receiver_statistics" => ReceiverStatistics::parse(p).map(Msg::ReceiverStatistics),
        "play_start" => Ok(Msg::PlayStart),
        "stream_type" => model::stream_type(p).map(Msg::StreamType),
        // Raw metadata, only with `publish_raw`.
        "ssnc/sdsc" => model::source_format(p).map(Msg::SourceFormat),
        "ssnc/odsc" => model::output_format(p).map(Msg::OutputFormat),
        "ssnc/abrt" => InputCount::parse(p).map(Msg::InputCount),
        "title" => model::optional_text(p).map(Msg::Title),
        "artist" => model::optional_text(p).map(Msg::Artist),
        "album" => model::optional_text(p).map(Msg::Album),
        "client_name" => model::optional_text(p).map(Msg::ClientName),
        "volume" => Volume::parse(p).map(Msg::Volume),
        "cover" => Ok(Msg::Cover(payload.clone())),
        _ => return Ok(None),
    };
    msg.map(Some).map_err(|error| ParseError {
        topic: topic.to_owned(),
        error,
    })
}

#[cfg(test)]
mod tests;
