use Agent::{Antigravity, Claude, Codex};
use agburn::aggregate::build_rows;
use agburn::metadata::{Agent, Metadata, SessionKey, SessionMetadata};
use agburn::pricing::session::PricedSession;

fn key(agent: Agent, id: &str) -> SessionKey {
    SessionKey {
        agent,
        id: id.into(),
    }
}

fn priced(agent: Agent, id: &str, cost: f64) -> PricedSession {
    PricedSession {
        key: key(agent, id),
        cost,
        input_tokens: 10,
        cache_tokens: 20,
        output_tokens: 3,
    }
}

fn link(metadata: &mut Metadata, child: &SessionKey, parent: &str) {
    metadata.record(
        child.clone(),
        SessionMetadata {
            parent_id: Some(parent.into()),
            ..SessionMetadata::default()
        },
    );
}

#[test]
fn colliding_root_and_child_ids_roll_up_independently_in_any_input_order() {
    let mut metadata = Metadata::default();
    let mut sessions = Vec::new();
    let agents = [
        (Claude, "Claude", 1.0),
        (Codex, "Codex", 2.0),
        (Antigravity, "Gravity", 3.0),
    ];
    for (agent, title, cost) in agents {
        metadata.record(
            key(agent, "root"),
            SessionMetadata {
                title: Some(title.into()),
                ..SessionMetadata::default()
            },
        );
        link(&mut metadata, &key(agent, "child"), "root");
        sessions.extend([priced(agent, "root", cost), priced(agent, "child", cost)]);
    }
    let original = sessions.clone();
    let rows = build_rows(&sessions, &metadata).unwrap();
    assert_eq!(rows.len(), 3);
    for (row, (agent, title, cost)) in rows.iter().zip(agents) {
        assert_eq!(row.key, key(agent, "root"));
        assert_eq!(row.title, title);
        assert_eq!(
            (row.main_cost(), row.child_cost(), row.total_cost()),
            (cost, cost, cost * 2.0)
        );
        assert_eq!(row.kids, 1);
        assert_eq!(row.input_tokens, 20);
        assert_eq!(row.cache_tokens, 40);
        assert_eq!(row.output_tokens, 6);
        let selected: Vec<_> = sessions
            .iter()
            .filter(|s| s.key.agent == agent)
            .cloned()
            .collect();
        assert_eq!(build_rows(&selected, &metadata).unwrap(), vec![row.clone()]);
    }
    assert_eq!(sessions, original);
    sessions.reverse();
    assert_eq!(build_rows(&sessions, &metadata).unwrap(), rows);
    assert_eq!(metadata.root_of(&key(Codex, "child")), key(Codex, "root"));
}

#[test]
fn first_duplicate_wins_for_costs_and_tokens() {
    let first = priced(Claude, "same", 2.0);
    let mut duplicate = first.clone();
    duplicate.cost = 99.0;
    duplicate.input_tokens = u64::MAX;
    let rows = build_rows(&[first, duplicate], &Metadata::default()).unwrap();
    assert_eq!(rows[0].total_cost(), 2.0);
    assert_eq!(rows[0].input_tokens, 10);
    assert_eq!(rows[0].kids, 0);
}

#[test]
fn deep_descendants_fold_into_an_unpriced_missing_root_once() {
    const DEPTH: usize = 256;
    let mut metadata = Metadata::default();
    let mut sessions = Vec::new();
    for index in 0..DEPTH {
        let id = index.to_string();
        link(&mut metadata, &key(Claude, &id), &(index + 1).to_string());
        sessions.push(priced(Claude, &id, 1.0));
    }
    sessions.push(sessions[0].clone());
    let rows = build_rows(&sessions, &metadata).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].key, key(Claude, &DEPTH.to_string()));
    assert_eq!(
        (rows[0].main_cost(), rows[0].child_cost(), rows[0].kids),
        (0.0, DEPTH as f64, DEPTH)
    );
    assert_eq!(rows[0].input_tokens, DEPTH as u64 * 10);
}

#[test]
fn self_link_counts_as_a_priced_root() {
    let mut metadata = Metadata::default();
    link(&mut metadata, &key(Codex, "self"), "self");
    let rows = build_rows(&[priced(Codex, "self", 2.0)], &metadata).unwrap();
    assert_eq!(
        (rows[0].main_cost(), rows[0].child_cost(), rows[0].kids),
        (2.0, 0.0, 0)
    );
}

#[test]
fn cycles_and_descendants_count_each_price_once_under_smallest_cycle_id() {
    let mut metadata = Metadata::default();
    let sessions: Vec<_> = [("z", "b"), ("b", "m"), ("m", "z"), ("a", "z")]
        .into_iter()
        .map(|(id, parent)| {
            link(&mut metadata, &key(Codex, id), parent);
            priced(Codex, id, 1.0)
        })
        .collect();
    let rows = build_rows(&sessions, &metadata).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].key, key(Codex, "b"));
    assert_eq!(
        (rows[0].main_cost(), rows[0].child_cost(), rows[0].kids),
        (1.0, 3.0, 3)
    );
}

#[test]
fn root_titles_preserve_empty_and_never_inherit_child_titles() {
    for title in [Some("Root title"), Some(""), None] {
        let mut metadata = Metadata::default();
        metadata.record(
            key(Claude, "root"),
            SessionMetadata {
                title: title.map(str::to_owned),
                ..SessionMetadata::default()
            },
        );
        metadata.record(
            key(Claude, "child"),
            SessionMetadata {
                parent_id: Some("root".into()),
                title: Some("Child title".into()),
                ..SessionMetadata::default()
            },
        );
        let rows = build_rows(&[priced(Claude, "child", 1.0)], &metadata).unwrap();
        assert_eq!(rows[0].title, title.unwrap_or("(untitled)"));
    }
}

#[test]
fn token_overflow_is_an_error_for_each_counter() {
    for field in ["input", "cache", "output"] {
        let mut metadata = Metadata::default();
        link(&mut metadata, &key(Claude, "child"), "root");
        let mut root = priced(Claude, "root", 1.0);
        match field {
            "input" => root.input_tokens = u64::MAX,
            "cache" => root.cache_tokens = u64::MAX,
            _ => root.output_tokens = u64::MAX,
        }
        let error = build_rows(&[root, priced(Claude, "child", 1.0)], &metadata).unwrap_err();
        assert!(error.contains(field), "{error}");
    }
}

#[test]
fn nonfinite_typed_costs_are_errors() {
    for cost in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let error = build_rows(&[priced(Claude, "root", cost)], &Metadata::default()).unwrap_err();
        assert!(error.contains("cost"), "{error}");
    }
}

#[test]
fn cost_overflow_is_an_error_for_children_and_combined_total() {
    for root_cost in [0.0, f64::MAX] {
        let mut metadata = Metadata::default();
        for id in ["a", "b"] {
            link(&mut metadata, &key(Claude, id), "root");
        }
        let sessions = [
            priced(Claude, "root", root_cost),
            priced(Claude, "a", f64::MAX),
            priced(Claude, "b", f64::MAX),
        ];
        let error = build_rows(&sessions, &metadata).unwrap_err();
        assert!(error.contains("cost"), "{error}");
    }
}

#[test]
fn normalized_compatibility_prices_form_three_trees_totaling_seventeen() {
    use agburn::pricing::{parse_sessions, session::normalize_unified_sessions};
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/migration_compatibility.json")).unwrap();
    let sessions = normalize_unified_sessions(
        &parse_sessions(&fixture["pricing_sessions"].to_string()).unwrap(),
    )
    .unwrap();
    let mut metadata = Metadata::default();
    for (agent, child, root) in [
        (
            Claude,
            "agent-abc123",
            "11111111-1111-4111-8111-111111111111",
        ),
        (
            Codex,
            "33333333-3333-4333-8333-333333333333",
            "22222222-2222-4222-8222-222222222222",
        ),
    ] {
        link(&mut metadata, &key(agent, child), root);
    }
    let rows = build_rows(&sessions, &metadata).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows.iter().map(|row| row.total_cost()).sum::<f64>(), 17.0);
    assert_eq!(rows.iter().map(|row| row.input_tokens).sum::<u64>(), 270);
    assert_eq!(rows.iter().map(|row| row.cache_tokens).sum::<u64>(), 1000);
    assert_eq!(rows.iter().map(|row| row.output_tokens).sum::<u64>(), 35);
    assert!(rows.windows(2).all(|pair| pair[0].key.id > pair[1].key.id));
}
