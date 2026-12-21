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
