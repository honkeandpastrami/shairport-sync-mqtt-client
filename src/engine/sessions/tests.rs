use super::*;
use crate::model::fixtures;

fn source(session: &str) -> SessionSource {
    SessionSource::parse(format!("{session}/Classic/ALAC/44100/S16_LE/2").as_bytes()).unwrap()
}

fn output(session: &str) -> SessionOutput {
    SessionOutput::parse(format!("{session}/44100/S32_LE/2").as_bytes()).unwrap()
}

#[test]
fn formats_need_both_descriptions_in_any_order() {
    let mut s = SessionStore::default();
    s.set_output(SessionOutput::parse(fixtures::SESSION_OUTPUT.as_bytes()).unwrap());
    assert!(s.formats("9f1c2a7be04d5531").is_none());
    s.set_source(SessionSource::parse(fixtures::SESSION_SOURCE_CLASSIC.as_bytes()).unwrap());
    let f = s.formats("9f1c2a7be04d5531").unwrap();
    assert_eq!(f.source.rate, 44100);
    assert_eq!(f.output.format, "S32_LE");
    assert!(s.formats("other").is_none());
}

#[test]
fn store_is_bounded_oldest_first() {
    let mut s = SessionStore::default();
    for i in 0..=CAPACITY {
        let id = format!("s{i}");
        s.set_source(source(&id));
        s.set_output(output(&id));
    }
    assert!(s.formats("s0").is_none());
    assert!(s.formats("s1").is_some());
    assert!(s.formats(&format!("s{CAPACITY}")).is_some());
}

#[test]
fn updating_a_known_session_does_not_evict() {
    let mut s = SessionStore::default();
    for i in 0..CAPACITY {
        s.set_source(source(&format!("s{i}")));
    }
    s.set_output(output("s0"));
    assert!(s.formats("s0").is_some());
}
