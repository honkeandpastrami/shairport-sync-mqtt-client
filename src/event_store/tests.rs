use super::*;
use crate::engine::events::{Kind, Severity};

fn event(id: u64, title: &str) -> Event {
    Event {
        id,
        ts: id as i64,
        kind: Kind::Dropouts,
        severity: Severity::Warn,
        title: title.into(),
        detail: String::new(),
    }
}

#[test]
fn round_trip_with_updates() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state/events.jsonl");
    let (mut store, loaded) = EventStore::open(&path, 10).unwrap();
    assert!(loaded.is_empty());
    store.append(&event(0, "1 dropout")).unwrap();
    store.append(&event(1, "other")).unwrap();
    store.append(&event(0, "3 dropouts")).unwrap();
    drop(store);
    let (_, loaded) = EventStore::open(&path, 10).unwrap();
    let titles: Vec<_> = loaded.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(titles, vec!["3 dropouts", "other"]);
    // Reopening compacted the file.
    assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 2);
}

#[test]
fn trims_at_startup_and_at_twice_keep() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("events.jsonl");
    let (mut store, _) = EventStore::open(&path, 3).unwrap();
    for id in 0..5 {
        store.append(&event(id, "e")).unwrap();
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 5);
    store.append(&event(5, "e")).unwrap();
    let lines = std::fs::read_to_string(&path).unwrap();
    assert_eq!(lines.lines().count(), 3);
    drop(store);
    let (_, loaded) = EventStore::open(&path, 2).unwrap();
    assert_eq!(loaded.iter().map(|e| e.id).collect::<Vec<_>>(), vec![4, 5]);
}

#[test]
fn unreadable_lines_are_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("events.jsonl");
    let good = serde_json::to_string(&event(7, "ok")).unwrap();
    std::fs::write(&path, format!("garbage\n\n{good}\n{{\"id\":1}}\n")).unwrap();
    let (_, loaded) = EventStore::open(&path, 10).unwrap();
    assert_eq!(loaded, vec![event(7, "ok")]);
}

#[test]
fn persisted_format() {
    let json = serde_json::to_string(&event(3, "2 dropouts")).unwrap();
    assert_eq!(
        json,
        r#"{"id":3,"ts":3,"kind":"dropouts","severity":"warn","title":"2 dropouts","detail":""}"#
    );
}
