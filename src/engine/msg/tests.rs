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
    assert_eq!(p("shairport/play_end", "--"), Ok(None));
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

#[test]
fn summary_topics() {
    assert!(matches!(
        p("shairport/player_statistics", fixtures::PLAYER_STATISTICS),
        Ok(Some(Msg::PlayerStatistics(_)))
    ));
    assert!(matches!(
        p("shairport/receiver_statistics", "0/0/3"),
        Ok(Some(Msg::ReceiverStatistics(_)))
    ));
    assert_eq!(p("shairport/play_start", "--"), Ok(Some(Msg::PlayStart)));
    assert_eq!(
        p("shairport/stream_type", "Buffered"),
        Ok(Some(Msg::StreamType(Some(StreamType::Buffered))))
    );
    assert_eq!(
        p("shairport/ssnc/sdsc", "AAC/48000/F24/5.1"),
        Ok(Some(Msg::SourceFormat(Some("AAC 48 kHz".into()))))
    );
    assert_eq!(
        p("shairport/ssnc/odsc", "44100/S32_LE/2"),
        Ok(Some(Msg::OutputFormat(Some("S32_LE 44.1 kHz".into()))))
    );
    assert!(matches!(
        p("shairport/ssnc/abrt", "64000/96000/48000"),
        Ok(Some(Msg::InputCount(_)))
    ));
}
