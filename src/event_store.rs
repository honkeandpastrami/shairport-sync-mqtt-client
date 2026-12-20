//! Event log on disk: JSON lines, one event each, appended as they happen.
//! A line with an `id` seen before replaces the earlier one (coalesced
//! dropouts). Trimmed to `keep` events at startup and whenever the file
//! reaches twice that many lines.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::engine::events::Event;

#[derive(Debug)]
pub struct EventStore {
    path: PathBuf,
    keep: usize,
    file: File,
    lines: usize,
}

impl EventStore {
    /// Opens (creating it and its directory if needed) and trims the log.
    /// Returns the store and the kept events, oldest first. Unreadable lines
    /// are skipped with a warning.
    pub fn open(path: &Path, keep: usize) -> Result<(Self, Vec<Event>)> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("cannot create {}", dir.display()))?;
        }
        let events = read(path)?;
        let kept: Vec<Event> = events.into_iter().rev().take(keep).rev().collect();
        rewrite(path, &kept)?;
        let file = append_handle(path)?;
        let store = Self {
            path: path.to_owned(),
            keep,
            file,
            lines: kept.len(),
        };
        Ok((store, kept))
    }

    /// Appends one event (new or updated).
    pub fn append(&mut self, event: &Event) -> Result<()> {
        let mut line = serde_json::to_string(event).context("cannot encode event")?;
        line.push('\n');
        self.file
            .write_all(line.as_bytes())
            .with_context(|| format!("cannot write {}", self.path.display()))?;
        self.lines += 1;
        if self.lines >= 2 * self.keep {
            self.trim()?;
        }
        Ok(())
    }

    fn trim(&mut self) -> Result<()> {
        let events = read(&self.path)?;
        let kept: Vec<Event> = events.into_iter().rev().take(self.keep).rev().collect();
        rewrite(&self.path, &kept)?;
        self.file = append_handle(&self.path)?;
        self.lines = kept.len();
        Ok(())
    }
}

/// Events in the file, by id (= creation order), the latest line for each id.
fn read(path: &Path) -> Result<Vec<Event>> {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    let mut events = BTreeMap::new();
    for (n, line) in BufReader::new(file).lines().enumerate() {
        let line = line.with_context(|| format!("cannot read {}", path.display()))?;
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<Event>(&line) {
            Ok(e) => {
                events.insert(e.id, e);
            }
            Err(e) => tracing::warn!(
                "{}:{}: skipping unreadable event: {e}",
                path.display(),
                n + 1
            ),
        }
    }
    Ok(events.into_values().collect())
}

/// Replaces the file atomically with `events`.
fn rewrite(path: &Path, events: &[Event]) -> Result<()> {
    let tmp = path.with_extension("jsonl.tmp");
    let mut out = String::new();
    for e in events {
        out.push_str(&serde_json::to_string(e).context("cannot encode event")?);
        out.push('\n');
    }
    std::fs::write(&tmp, out).with_context(|| format!("cannot write {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("cannot replace {}", path.display()))
}

fn append_handle(path: &Path) -> Result<File> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .with_context(|| format!("cannot open {}", path.display()))
}

#[cfg(test)]
mod tests {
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
}
