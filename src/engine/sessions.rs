//! Session formats by session identifier (MQTT-RECEIVER.md §4.2, §5.1).

use std::collections::VecDeque;

use crate::model::{SessionOutput, SessionSource};

/// Sessions remembered; older ones are forgotten first.
pub const CAPACITY: usize = 16;

#[derive(Debug, Clone, PartialEq)]
pub struct Formats {
    pub source: SessionSource,
    pub output: SessionOutput,
}

#[derive(Debug, Default)]
struct Entry {
    session: String,
    source: Option<SessionSource>,
    output: Option<SessionOutput>,
}

#[derive(Debug, Default)]
pub struct SessionStore {
    /// Oldest first.
    entries: VecDeque<Entry>,
}

impl SessionStore {
    pub fn set_source(&mut self, source: SessionSource) {
        let session = source.session.clone();
        self.entry(&session).source = Some(source);
    }

    pub fn set_output(&mut self, output: SessionOutput) {
        let session = output.session.clone();
        self.entry(&session).output = Some(output);
    }

    /// Both descriptions, once known.
    pub fn formats(&self, session: &str) -> Option<Formats> {
        let e = self.entries.iter().find(|e| e.session == session)?;
        Some(Formats {
            source: e.source.clone()?,
            output: e.output.clone()?,
        })
    }

    /// The source description alone, if known.
    pub fn source(&self, session: &str) -> Option<&SessionSource> {
        self.entries
            .iter()
            .find(|e| e.session == session)?
            .source
            .as_ref()
    }

    fn entry(&mut self, session: &str) -> &mut Entry {
        if let Some(i) = self.entries.iter().position(|e| e.session == session) {
            return &mut self.entries[i];
        }
        if self.entries.len() == CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back(Entry {
            session: session.to_owned(),
            ..Entry::default()
        });
        self.entries.back_mut().expect("just pushed")
    }
}

#[cfg(test)]
mod tests;
