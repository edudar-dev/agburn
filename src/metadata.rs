use chrono::{DateTime, FixedOffset};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Agent {
    Claude,
    Codex,
    Antigravity,
}

/// Agent-qualified identity; callers validate raw session IDs before construction.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SessionKey {
    pub agent: Agent,
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionMetadata {
    pub title: Option<String>,
    /// Display name of the app that owns the session's data folder.
    pub source: Option<&'static str>,
    pub started: Option<DateTime<FixedOffset>>,
    pub updated: Option<DateTime<FixedOffset>>,
    /// A session ID in the same agent as the owning key.
    pub parent_id: Option<String>,
}

#[derive(Debug, Default)]
pub struct Metadata {
    sessions: HashMap<SessionKey, SessionMetadata>,
    pub launches: Option<crate::launch::Launches>,
}

impl Metadata {
    /// Join independent provider scans. Session and start keys are agent-qualified.
    pub fn merge_agent(&mut self, other: Self) {
        self.sessions.extend(other.sessions);
        if let Some(launches) = other.launches {
            if let Some(existing) = &mut self.launches {
                existing.merge_agent(launches);
            } else {
                self.launches = Some(launches);
            }
        }
    }

    /// Merge a record: widen spans and replace provided titles/parents, including "".
    /// Missing fields preserve existing values; timestamps compare by instant.
    pub fn record(&mut self, key: SessionKey, record: SessionMetadata) {
        let stored = self.sessions.entry(key).or_default();
        if record.title.is_some() {
            stored.title = record.title;
        }
        if record.source.is_some() {
            stored.source = record.source;
        }
        if record.parent_id.is_some() {
            stored.parent_id = record.parent_id;
        }
        if let Some(started) = record.started
            && stored.started.is_none_or(|previous| started < previous)
        {
            stored.started = Some(started);
        }
        if let Some(updated) = record.updated
            && stored.updated.is_none_or(|previous| updated > previous)
        {
            stored.updated = Some(updated);
        }
    }

    pub fn get(&self, key: &SessionKey) -> Option<&SessionMetadata> {
        self.sessions.get(key)
    }

    pub(crate) fn title(&self, key: &SessionKey) -> String {
        self.get(key)
            .and_then(|record| record.title.clone())
            .unwrap_or_else(|| "(untitled)".into())
    }

    /// Follow same-agent parents, returning even a root without metadata.
    /// Cycles resolve to their lexicographically smallest ID, including for descendants.
    /// Self-links are roots. Resolution does not depend on record or traversal order.
    pub fn root_of(&self, key: &SessionKey) -> SessionKey {
        let mut current = key.clone();
        let mut positions = HashMap::new();
        let mut path: Vec<String> = Vec::new();
        loop {
            if let Some(&cycle_start) = positions.get(&current.id) {
                for id in &path[cycle_start..] {
                    if id < &current.id {
                        current.id = id.clone();
                    }
                }
                return current;
            }
            positions.insert(current.id.clone(), path.len());
            path.push(current.id.clone());
            match self
                .get(&current)
                .and_then(|record| record.parent_id.as_ref())
            {
                Some(parent) => current.id = parent.clone(),
                None => return current,
            }
        }
    }
}
