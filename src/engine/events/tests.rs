use super::*;

fn faults(missing: u64, breaks: u64) -> Faults {
    Faults {
        missing_packets: Some(missing),
        resyncs: Some(0),
        underruns: Some(breaks),
    }
}

#[test]
fn push_keeps_the_last_shown_newest_first() {
    let mut log = EventLog::new(2, vec![]);
    for (i, kind) in [
        Kind::StartedPlaying,
        Kind::StoppedPlaying,
        Kind::ConnectionLost,
    ]
    .into_iter()
    .enumerate()
    {
        log.push(kind, i as i64, "t", "d");
    }
    let kinds: Vec<_> = log.recent().map(|e| e.kind).collect();
    assert_eq!(kinds, vec![Kind::ConnectionLost, Kind::StoppedPlaying]);
    assert_eq!(log.recent().next().unwrap().severity, Severity::Error);
}

#[test]
fn ids_continue_after_loaded_events() {
    let loaded = vec![Event {
        id: 41,
        ts: 0,
        kind: Kind::StoppedPlaying,
        severity: Severity::Info,
        title: "t".into(),
        detail: String::new(),
    }];
    let mut log = EventLog::new(8, loaded);
    assert_eq!(log.push(Kind::Recovered, 1, "t", "").id, 42);
    assert_eq!(log.recent().count(), 2);
}

#[test]
fn consecutive_dropouts_coalesce() {
    let t0 = Instant::now();
    let mut log = EventLog::new(8, vec![]);
    let first = log.dropouts(&faults(2, 0), t0, 100);
    assert_eq!(
        (first.title.as_str(), first.detail.as_str()),
        ("2 dropouts", "Missing packets")
    );
    let second = log.dropouts(&faults(0, 1), t0 + Duration::from_secs(50), 150);
    assert_eq!(second.id, first.id);
    assert_eq!(second.ts, 100, "keeps the time of the first window");
    assert_eq!(second.title, "3 dropouts");
    assert_eq!(second.detail, "Missing packets, Underruns");
    assert_eq!(log.recent().count(), 1);
    assert_eq!(log.recent().next().unwrap().title, "3 dropouts");
}

#[test]
fn dropouts_after_a_gap_are_a_new_event() {
    let t0 = Instant::now();
    let mut log = EventLog::new(8, vec![]);
    let first = log.dropouts(&faults(1, 0), t0, 100);
    assert_eq!(first.title, "1 dropout");
    let second = log.dropouts(&faults(1, 0), t0 + Duration::from_secs(61), 161);
    assert_ne!(second.id, first.id);
    assert_eq!(second.title, "1 dropout");
    assert_eq!(log.recent().count(), 2);
}

#[test]
fn coalescing_measures_from_the_latest_faulty_window() {
    let t0 = Instant::now();
    let mut log = EventLog::new(8, vec![]);
    let first = log.dropouts(&faults(1, 0), t0, 0);
    log.dropouts(&faults(1, 0), t0 + Duration::from_secs(40), 40);
    let third = log.dropouts(&faults(1, 0), t0 + Duration::from_secs(90), 90);
    assert_eq!(third.id, first.id);
    assert_eq!(third.title, "3 dropouts");
}

#[test]
fn coalesced_event_is_updated_even_after_other_events() {
    let t0 = Instant::now();
    let mut log = EventLog::new(8, vec![]);
    let first = log.dropouts(&faults(1, 0), t0, 0);
    log.push(Kind::Stalled, 5, "Stalled", "");
    let again = log.dropouts(&faults(1, 0), t0 + Duration::from_secs(10), 10);
    assert_eq!(again.id, first.id);
    let titles: Vec<_> = log.recent().map(|e| e.title.clone()).collect();
    assert_eq!(titles, vec!["Stalled", "2 dropouts"]);
}

/// The log on disk outlives upgrades.
#[test]
fn events_of_kinds_no_longer_used_still_load() {
    let line =
        r#"{"id":7,"ts":1,"kind":"crashed","severity":"error","title":"Crashed","detail":"d"}"#;
    let e: Event = serde_json::from_str(line).unwrap();
    assert_eq!((e.kind, e.severity), (Kind::Other, Severity::Error));
    assert_eq!(e.title, "Crashed");
}
