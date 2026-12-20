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
mod tests {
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
}
