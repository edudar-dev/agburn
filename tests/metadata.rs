use agburn::metadata::{Agent, Metadata, SessionKey, SessionMetadata};
use agburn::timestamps::parse_timestamp;

fn key(agent: Agent, id: &str) -> SessionKey {
    SessionKey {
        agent,
        id: id.into(),
    }
}

fn link(metadata: &mut Metadata, agent: Agent, subagent: &str, parent: &str) {
    metadata.record(
        key(agent, subagent),
        SessionMetadata {
            parent_id: Some(parent.into()),
            ..SessionMetadata::default()
        },
    );
}

#[test]
fn colliding_ids_keep_titles_spans_and_parents_within_each_agent() {
    let records = [
        (
            Agent::Claude,
            "claude-root",
            "Claude title",
            "2026-11-30T09:00Z",
        ),
        (
            Agent::Codex,
            "codex-root",
            "Codex title",
            "2026-11-30T10:00Z",
        ),
        (
            Agent::Antigravity,
            "gravity-root",
            "Gravity title",
            "2026-11-30T11:00Z",
        ),
    ];
    for reverse in [false, true] {
        let mut metadata = Metadata::default();
        let mut ordered = records.to_vec();
        if reverse {
            ordered.reverse();
        }
        for (agent, parent, title, time) in ordered {
            metadata.record(
                key(agent, "same"),
                SessionMetadata {
                    title: Some(title.into()),
                    started: parse_timestamp(time),
                    updated: parse_timestamp(time),
                    parent_id: Some(parent.into()),
                    source: None,
                },
            );
        }
        for (agent, parent, title, time) in records {
            assert_eq!(metadata.root_of(&key(agent, "same")), key(agent, parent));
            let record = metadata.get(&key(agent, "same")).unwrap();
            assert_eq!(record.title.as_deref(), Some(title));
            assert_eq!(record.started, parse_timestamp(time));
            assert_eq!(record.updated, parse_timestamp(time));
        }
        link(&mut metadata, Agent::Codex, "claude-root", "foreign-root");
        assert_eq!(
            metadata.root_of(&key(Agent::Claude, "same")),
            key(Agent::Claude, "claude-root")
        );
    }
}

#[test]
fn partial_records_widen_spans_by_instant_and_preserve_absent_fields() {
    let mut metadata = Metadata::default();
    let session = key(Agent::Codex, "session");
    let initial = SessionMetadata {
        title: Some("Original".into()),
        started: parse_timestamp("2026-11-30T10:00Z"),
        updated: parse_timestamp("2026-11-30T11:00Z"),
        parent_id: Some("old-parent".into()),
        source: None,
    };
    metadata.record(session.clone(), initial.clone());
    metadata.record(
        session.clone(),
        SessionMetadata {
            started: parse_timestamp("2026-11-30T11:00+02:00"),
            updated: parse_timestamp("2026-11-30T10:00-02:00"),
            parent_id: Some("new-parent".into()),
            ..SessionMetadata::default()
        },
    );
    assert_eq!(metadata.root_of(&session), key(Agent::Codex, "new-parent"));
    metadata.record(session.clone(), initial.clone());
    metadata.record(session.clone(), SessionMetadata::default());
    let merged = metadata.get(&session).unwrap();
    assert_eq!(merged.started, parse_timestamp("2026-11-30T09:00Z"));
    assert_eq!(merged.updated, parse_timestamp("2026-11-30T12:00Z"));
    assert_eq!(merged.title, initial.title);
    assert_eq!(merged.parent_id, initial.parent_id);
    assert_eq!(initial.started, parse_timestamp("2026-11-30T10:00Z"));
}

#[test]
fn provided_empty_title_clears_an_existing_title() {
    let mut metadata = Metadata::default();
    let session = key(Agent::Codex, "session");
    for title in ["Original", "Replacement", ""] {
        metadata.record(
            session.clone(),
            SessionMetadata {
                title: Some(title.into()),
                ..SessionMetadata::default()
            },
        );
        assert_eq!(
            metadata.get(&session).unwrap().title.as_deref(),
            Some(title)
        );
    }
    metadata.record(session.clone(), SessionMetadata::default());
    assert_eq!(metadata.get(&session).unwrap().title.as_deref(), Some(""));
}

#[test]
fn deep_chains_resolve_to_missing_roots_without_recursion() {
    const CHAIN_LENGTH: usize = 2048;
    let mut metadata = Metadata::default();
    for index in 0..CHAIN_LENGTH {
        link(
            &mut metadata,
            Agent::Claude,
            &index.to_string(),
            &(index + 1).to_string(),
        );
    }
    let root = key(Agent::Claude, &CHAIN_LENGTH.to_string());
    assert_eq!(metadata.root_of(&key(Agent::Claude, "0")), root);
    assert_eq!(metadata.get(&root), None);
    assert_eq!(metadata.root_of(&root), root);
}

#[test]
fn self_links_resolve_to_their_own_agent_qualified_key() {
    let mut metadata = Metadata::default();
    link(&mut metadata, Agent::Antigravity, "self", "self");
    let session = key(Agent::Antigravity, "self");
    assert_eq!(metadata.root_of(&session), session);
}

#[test]
fn cycles_and_descendants_choose_the_smallest_cycle_id_in_any_order() {
    let links = [("z", "b"), ("b", "m"), ("m", "z"), ("a", "z"), ("0", "a")];
    for reverse in [false, true] {
        let mut metadata = Metadata::default();
        let mut ordered = links.to_vec();
        if reverse {
            ordered.reverse();
        }
        for (subagent, parent) in ordered {
            link(&mut metadata, Agent::Codex, subagent, parent);
        }
        for (subagent, _) in links {
            assert_eq!(
                metadata.root_of(&key(Agent::Codex, subagent)),
                key(Agent::Codex, "b")
            );
        }
    }
}
