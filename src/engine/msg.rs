//! Turns `<topic>/...` publishes into typed messages.

use bytes::Bytes;

use crate::model::{
    self, ClockStatus, DeviceState, Instance, PayloadError, SessionOutput, SessionSource, Stats,
    Status, Volume,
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
mod tests {
    use super::*;
    use crate::model::fixtures;

    fn p(topic: &str, payload: &str) -> Result<Option<Msg>, ParseError> {
        parse(
            "shairport",
            topic,
            &Bytes::copy_from_slice(payload.as_bytes()),
        )
    }

    #[test]
    fn known_topics() {
        assert_eq!(
            p("shairport/status", "online"),
            Ok(Some(Msg::Status(Status::Online)))
        );
        assert_eq!(p("shairport/playing", "1"), Ok(Some(Msg::Playing(true))));
        assert_eq!(
            p("shairport/clock_status", ""),
            Ok(Some(Msg::ClockStatus(None)))
        );
        assert_eq!(
            p("shairport/title", "Song"),
            Ok(Some(Msg::Title(Some("Song".into()))))
        );
        assert!(matches!(
            p("shairport/stats", fixtures::STATS),
            Ok(Some(Msg::Stats(_)))
        ));
        assert!(matches!(
            p("shairport/instance", fixtures::INSTANCE),
            Ok(Some(Msg::Instance(_)))
        ));
    }

    #[test]
    fn ignored_topics() {
        assert_eq!(p("shairport/remote", "play"), Ok(None));
        assert_eq!(p("shairport/ssnc/stat", "x"), Ok(None));
        assert_eq!(p("shairport/play_start", "--"), Ok(None));
        assert_eq!(p("shairportx/status", "online"), Ok(None));
        assert_eq!(p("other/status", "online"), Ok(None));
    }

    #[test]
    fn errors_name_the_topic() {
        let e = p("shairport/status", "maybe").unwrap_err();
        assert_eq!(e.topic, "shairport/status");
        assert!(e.to_string().contains("maybe"));
    }

    #[test]
    fn nested_base_topic() {
        let m = parse(
            "home/airplay",
            "home/airplay/active",
            &Bytes::from_static(b"0"),
        );
        assert_eq!(m, Ok(Some(Msg::Active(false))));
    }
}
