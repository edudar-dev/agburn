use Agent::{Antigravity, Claude, Codex};
use agburn::aggregate::{UNATTRIBUTED_MODEL, build_rows, select, watch_report};
use agburn::metadata::{Agent, Metadata, SessionKey, SessionMetadata};
use agburn::pricing::session::{ModelUsage, PricedSession};
use agburn::timestamps::parse_timestamp;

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
        started: None,
        updated: None,
        models: Vec::new(),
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
fn launcher_details_fit_without_changing_the_report() {
    use agburn::launch::{Command, Launches};
    use agburn::render::watch_details;
    use unicode_width::UnicodeWidthStr;
    let mut meta = Metadata::default();
    let owner = key(Claude, "owner");
    meta.record(
        owner.clone(),
        SessionMetadata {
            title: Some("界".repeat(40)),
            ..Default::default()
        },
    );
    let child = priced(Antigravity, "child", 5.0);
    let baseline = watch_report(std::slice::from_ref(&child), &meta, None, None).unwrap();
    let at = parse_timestamp("2026-01-01T00:00:00Z").unwrap();
    let mut facts = Launches::new("/home/user".into(), "/tmp".into());
    let folder = std::env::temp_dir().join("repo");
    facts.start(child.key.clone(), at, folder.clone());
    facts.command(Command {
        owner,
        started: at,
        ended: Some(at),
        folder,
        text: "run".into(),
    });
    meta.launches = Some(facts);
    let mut linked = watch_report(&[child], &meta, None, None).unwrap();
    const WIDTH: usize = 32;
    let lines = watch_details(&linked.rows[0], *at.offset(), WIDTH);
    let line = lines
        .iter()
        .find(|line| line.starts_with("Launched by  claude"))
        .unwrap();
    assert!(line.ends_with('…') && line.width() <= WIDTH);
    linked.rows[0].launcher = None;
    assert_eq!(baseline.rows, linked.rows);
}

#[test]
fn watch_subagents_reconcile_without_inheriting_descendant_usage() {
    let mut metadata = Metadata::default();
    let subagent = key(Claude, "subagent");
    let leaf = key(Claude, "leaf");
    let started = parse_timestamp("2026-11-30T09:00:00Z");
    let updated = parse_timestamp("2026-11-30T10:00:00Z");
    metadata.record(
        subagent.clone(),
        SessionMetadata {
            title: Some("Worker".into()),
            started,
            parent_id: Some("missing".into()),
            ..SessionMetadata::default()
        },
    );
    link(&mut metadata, &leaf, "subagent");
    let mut first = priced(Claude, "subagent", 1.0);
    first.models.push(usage("model", first.cost));
    let mut resumed = priced(Claude, "subagent", 2.0);
    resumed.updated = updated;
    resumed.models.push(usage("model", resumed.cost));
    let mut free = priced(Claude, "leaf", 0.0);
    free.models.push(ModelUsage {
        is_unpriced: true,
        ..usage("unknown", 0.0)
    });
    let sessions = [first.clone(), free, resumed, first];
    let report = watch_report(&sessions, &metadata, updated, Some(1)).unwrap();
    let ordinary = select(build_rows(&sessions, &metadata).unwrap(), updated, Some(1));
    assert_eq!(report.rows, ordinary);
    assert_eq!(report.rows.len(), 1);
    let root = &report.rows[0];
    assert_eq!(root.key, key(Claude, "missing"));
    let subagents = &report.subagents[&root.key];
    assert_eq!(subagents.len(), root.subagents);
    assert_eq!(
        subagents.values().map(|row| row.total_cost()).sum::<f64>(),
        root.subagent_cost()
    );
    let worker = &subagents[&subagent];
    assert_eq!(worker.title, "Worker");
    assert_eq!((worker.started, worker.updated), (started, updated));
    assert_eq!(worker.subagents, 0);
    assert_eq!(worker.total_cost(), 3.0);
    assert_eq!(
        (
            worker.input_tokens,
            worker.cache_tokens,
            worker.output_tokens
        ),
        (20, 40, 6)
    );
    assert_eq!(
        worker.models(),
        &[ModelUsage {
            input_tokens: 20,
            cache_tokens: 40,
            output_tokens: 6,
            ..usage("model", 3.0)
        }]
    );
    assert_eq!(subagents[&leaf].title, "(untitled)");
    assert_eq!(subagents[&leaf].updated, None);
    assert_eq!(subagents[&leaf].total_cost(), 0.0);
    assert_eq!(subagents[&leaf].models()[0].known_cost(), None);
}

#[test]
fn watch_subagents_follow_selected_agent_qualified_roots() {
    let mut metadata = Metadata::default();
    for agent in [Claude, Codex] {
        link(&mut metadata, &key(agent, "subagent"), "root");
    }
    let mut free = priced(Claude, "subagent", 0.0);
    free.models.push(usage("free", 0.0));
    let sessions = [free, priced(Codex, "subagent", 2.0)];
    let report = watch_report(&sessions, &metadata, None, Some(1)).unwrap();
    assert_eq!(report.subagents.len(), 1);
    let root = &report.rows[0];
    assert_eq!(root.key, key(Claude, "root"));
    assert_eq!(root.subagent_cost(), 0.0);
    let subagents = &report.subagents[&root.key];
    assert_eq!(subagents.len(), root.subagents);
    assert_eq!(subagents[&key(Claude, "subagent")].total_cost(), 0.0);
    assert_eq!(
        subagents[&key(Claude, "subagent")].models()[0].known_cost(),
        Some(0.0)
    );
}

#[test]
fn colliding_root_and_subagent_ids_roll_up_independently_in_any_input_order() {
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
        link(&mut metadata, &key(agent, "subagent"), "root");
        sessions.extend([priced(agent, "root", cost), priced(agent, "subagent", cost)]);
    }
    let original = sessions.clone();
    let rows = build_rows(&sessions, &metadata).unwrap();
    assert_eq!(rows.len(), 3);
    for (row, (agent, title, cost)) in rows.iter().zip(agents) {
        assert_eq!(row.key, key(agent, "root"));
        assert_eq!(row.title, title);
        assert_eq!(
            (row.main_cost(), row.subagent_cost(), row.total_cost()),
            (cost, cost, cost * 2.0)
        );
        assert_eq!(row.subagents, 1);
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
    assert_eq!(
        metadata.root_of(&key(Codex, "subagent")),
        key(Codex, "root")
    );
}

#[test]
fn root_session_split_over_several_records_adds_them_up() {
    let first = priced(Codex, "split", 2.0);
    let continuation = priced(Codex, "split", 3.0);
    let rows = build_rows(&[first, continuation], &Metadata::default()).unwrap();
    assert_eq!((rows[0].main_cost(), rows[0].subagent_cost()), (5.0, 0.0));
    assert_eq!(
        (
            rows[0].input_tokens,
            rows[0].cache_tokens,
            rows[0].output_tokens
        ),
        (20, 40, 6)
    );
}

#[test]
fn subagent_session_split_over_several_records_is_one_subagent() {
    let mut metadata = Metadata::default();
    link(&mut metadata, &key(Codex, "subagent"), "root");
    let first = priced(Codex, "subagent", 2.0);
    let continuation = priced(Codex, "subagent", 3.0);
    let rows = build_rows(&[first, continuation], &metadata).unwrap();
    assert_eq!((rows[0].subagent_cost(), rows[0].subagents), (5.0, 1));
    assert_eq!(rows[0].input_tokens, 20);
}

#[test]
fn repeated_identical_record_is_counted_once() {
    let record = priced(Claude, "same", 2.0);
    let rows = build_rows(&[record.clone(), record], &Metadata::default()).unwrap();
    assert_eq!((rows[0].total_cost(), rows[0].input_tokens), (2.0, 10));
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
        (
            rows[0].main_cost(),
            rows[0].subagent_cost(),
            rows[0].subagents
        ),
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
        (
            rows[0].main_cost(),
            rows[0].subagent_cost(),
            rows[0].subagents
        ),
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
        (
            rows[0].main_cost(),
            rows[0].subagent_cost(),
            rows[0].subagents
        ),
        (1.0, 3.0, 3)
    );
}

#[test]
fn root_titles_preserve_empty_and_never_inherit_subagent_titles() {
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
            key(Claude, "subagent"),
            SessionMetadata {
                parent_id: Some("root".into()),
                title: Some("Subagent title".into()),
                ..SessionMetadata::default()
            },
        );
        let rows = build_rows(&[priced(Claude, "subagent", 1.0)], &metadata).unwrap();
        assert_eq!(rows[0].title, title.unwrap_or("(untitled)"));
    }
}

#[test]
fn token_overflow_is_an_error_for_each_counter() {
    for field in ["input", "cache", "output"] {
        let mut metadata = Metadata::default();
        link(&mut metadata, &key(Claude, "subagent"), "root");
        let mut root = priced(Claude, "root", 1.0);
        match field {
            "input" => root.input_tokens = u64::MAX,
            "cache" => root.cache_tokens = u64::MAX,
            _ => root.output_tokens = u64::MAX,
        }
        let error = build_rows(&[root, priced(Claude, "subagent", 1.0)], &metadata).unwrap_err();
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
fn cost_overflow_is_an_error_for_subagents_and_combined_total() {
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
    for (agent, subagent, root) in [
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
        link(&mut metadata, &key(agent, subagent), root);
    }
    let rows = build_rows(&sessions, &metadata).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows.iter().map(|row| row.total_cost()).sum::<f64>(), 17.0);
    assert_eq!(rows.iter().map(|row| row.input_tokens).sum::<u64>(), 270);
    assert_eq!(rows.iter().map(|row| row.cache_tokens).sum::<u64>(), 1000);
    assert_eq!(rows.iter().map(|row| row.output_tokens).sum::<u64>(), 35);
    assert!(rows.windows(2).all(|pair| pair[0].key.id > pair[1].key.id));
}

#[test]
fn tree_timestamps_merge_pricing_and_metadata_across_root_and_subagents() {
    let mut metadata = Metadata::default();
    metadata.record(
        key(Claude, "root"),
        SessionMetadata {
            started: parse_timestamp("2026-11-30T09:00:00Z"),
            updated: parse_timestamp("2026-11-30T09:30:00Z"),
            ..SessionMetadata::default()
        },
    );
    metadata.record(
        key(Claude, "subagent-1"),
        SessionMetadata {
            parent_id: Some("root".into()),
            started: parse_timestamp("2026-11-30T08:45:00Z"),
            ..SessionMetadata::default()
        },
    );
    metadata.record(
        key(Claude, "subagent-2"),
        SessionMetadata {
            parent_id: Some("root".into()),
            updated: parse_timestamp("2026-11-30T11:00:00+02:00"),
            ..SessionMetadata::default()
        },
    );
    link(&mut metadata, &key(Claude, "subagent-3"), "root");

    let mut subagent_1 = priced(Claude, "subagent-1", 1.0);
    subagent_1.started = parse_timestamp("2026-11-30T08:30:00Z");

    let mut subagent_2 = priced(Claude, "subagent-2", 1.0);
    subagent_2.started = parse_timestamp("2026-11-30T10:00:00+02:00");

    let mut subagent_3 = priced(Claude, "subagent-3", 1.0);
    subagent_3.updated = parse_timestamp("2026-11-30T12:00:00-05:00");

    let mut start_only = priced(Codex, "start-only", 1.0);
    start_only.started = parse_timestamp("2026-11-29T10:00:00Z");

    let rows = build_rows(
        &[
            priced(Claude, "root", 2.0),
            subagent_1,
            subagent_2,
            subagent_3,
            start_only,
            priced(Antigravity, "untimed", 1.0),
        ],
        &metadata,
    )
    .unwrap();

    let claude_row = rows.iter().find(|r| r.key == key(Claude, "root")).unwrap();
    assert_eq!(
        (claude_row.started, claude_row.updated),
        (
            parse_timestamp("2026-11-30T10:00:00+02:00"),
            parse_timestamp("2026-11-30T12:00:00-05:00"),
        )
    );
    let start_only_row = rows
        .iter()
        .find(|r| r.key == key(Codex, "start-only"))
        .unwrap();
    assert_eq!(
        (start_only_row.started, start_only_row.updated),
        (
            parse_timestamp("2026-11-29T10:00:00Z"),
            parse_timestamp("2026-11-29T10:00:00Z"),
        )
    );
    let untimed_row = rows
        .iter()
        .find(|r| r.key == key(Antigravity, "untimed"))
        .unwrap();
    assert_eq!((untimed_row.started, untimed_row.updated), (None, None));
}

#[test]
fn rows_sort_by_updated_instant_descending_then_id_descending_then_agent_ascending() {
    let mut s_early = priced(Claude, "z-early", 1.0);
    s_early.updated = parse_timestamp("2026-11-30T11:00:00+03:00");

    let mut s_mid = priced(Claude, "a-mid", 1.0);
    s_mid.updated = parse_timestamp("2026-11-30T09:00:00Z");

    let mut s_tie_a_codex = priced(Codex, "a-tie", 1.0);
    s_tie_a_codex.updated = parse_timestamp("2026-11-30T10:00:00Z");

    let mut s_tie_a_claude = priced(Claude, "a-tie", 1.0);
    s_tie_a_claude.updated = parse_timestamp("2026-11-30T12:00:00+02:00");

    let mut s_tie_b = priced(Antigravity, "b-tie", 1.0);
    s_tie_b.updated = parse_timestamp("2026-11-30T08:00:00-02:00");

    let s_none_b = priced(Claude, "b-none", 1.0);
    let s_none_a_codex = priced(Codex, "a-none", 1.0);
    let s_none_a_claude = priced(Claude, "a-none", 1.0);

    let rows = build_rows(
        &[
            s_none_a_codex,
            s_early,
            s_tie_a_codex,
            s_none_b,
            s_mid,
            s_tie_b,
            s_none_a_claude,
            s_tie_a_claude,
        ],
        &Metadata::default(),
    )
    .unwrap();

    let ordered_keys: Vec<_> = rows
        .iter()
        .map(|row| (row.key.agent, row.key.id.as_str()))
        .collect();
    assert_eq!(
        ordered_keys,
        [
            (Antigravity, "b-tie"),
            (Claude, "a-tie"),
            (Codex, "a-tie"),
            (Claude, "a-mid"),
            (Claude, "z-early"),
            (Claude, "b-none"),
            (Claude, "a-none"),
            (Codex, "a-none"),
        ]
    );
}

#[test]
fn select_filters_by_inclusive_cutoff_and_excludes_missing_updated() {
    let mut after = priced(Claude, "after", 1.0);
    after.updated = parse_timestamp("2026-11-30T10:00:01Z");

    let mut exact = priced(Claude, "exact", 1.0);
    exact.updated = parse_timestamp("2026-11-30T12:00:00+02:00");

    let mut before = priced(Claude, "before", 1.0);
    before.updated = parse_timestamp("2026-11-30T09:59:59Z");

    let missing = priced(Claude, "missing", 1.0);
    let rows = build_rows(&[after, exact, before, missing], &Metadata::default()).unwrap();
    assert_eq!(select(rows.clone(), None, None).len(), 4);

    let cutoff = parse_timestamp("2026-11-30T10:00:00Z");
    let selected = select(rows, cutoff, None);
    let ids: Vec<_> = selected.iter().map(|r| r.key.id.as_str()).collect();
    assert_eq!(ids, ["after", "exact"]);
}

#[test]
fn select_applies_limit_before_computing_share_pct() {
    let mut r1 = priced(Claude, "r1", 4.0);
    r1.updated = parse_timestamp("2026-11-30T12:00:00Z");
    let mut r2 = priced(Claude, "r2", 3.0);
    r2.updated = parse_timestamp("2026-11-30T11:00:00Z");
    let mut r3 = priced(Claude, "r3", 3.0);
    r3.updated = parse_timestamp("2026-11-30T10:00:00Z");

    let rows = build_rows(&[r1, r2, r3], &Metadata::default()).unwrap();
    assert!(select(rows.clone(), None, Some(0)).is_empty());

    let limited = select(rows, None, Some(2));
    let shares: Vec<_> = limited
        .iter()
        .map(|r| (r.key.id.as_str(), r.share_pct))
        .collect();
    assert_eq!(shares, [("r1", 57.1), ("r2", 42.9)]);
}

#[test]
fn select_computes_shares_from_cost_then_tokens_then_zero() {
    let mut a = priced(Claude, "b-high", 0.0);
    a.input_tokens = 200;
    a.cache_tokens = 100;
    a.output_tokens = 0;

    let mut b = priced(Claude, "a-low", 0.0);
    b.input_tokens = 50;
    b.cache_tokens = 50;
    b.output_tokens = 0;

    let token_rows = select(
        build_rows(&[a, b], &Metadata::default()).unwrap(),
        None,
        None,
    );
    assert_eq!(
        token_rows.iter().map(|r| r.share_pct).collect::<Vec<_>>(),
        [75.0, 25.0]
    );

    let mut zero = priced(Claude, "zero", 0.0);
    zero.input_tokens = 0;
    zero.cache_tokens = 0;
    zero.output_tokens = 0;
    let zero_rows = select(
        build_rows(&[zero], &Metadata::default()).unwrap(),
        None,
        None,
    );
    assert_eq!(zero_rows[0].share_pct, 0.0);
}

#[test]
fn row_metrics_cover_total_tokens_cache_pct_and_duration_seconds() {
    let mut full = priced(Claude, "full", 1.0);
    full.input_tokens = u64::MAX;
    full.cache_tokens = u64::MAX;
    full.output_tokens = u64::MAX;
    full.started = parse_timestamp("2026-11-30T09:00:00.500000Z");
    full.updated = parse_timestamp("2026-11-30T11:00:00Z");

    let mut zero_cache_denom = priced(Claude, "zero-cache", 0.0);
    zero_cache_denom.input_tokens = 0;
    zero_cache_denom.cache_tokens = 0;

    let mut metadata = Metadata::default();
    metadata.record(
        key(Claude, "clamped"),
        SessionMetadata {
            started: parse_timestamp("2026-11-30T12:00:00Z"),
            ..SessionMetadata::default()
        },
    );
    let mut clamped = priced(Claude, "clamped", 0.0);
    clamped.updated = parse_timestamp("2026-11-30T11:00:00Z");

    let rows = build_rows(&[full, zero_cache_denom, clamped], &metadata).unwrap();
    let full_row = rows.iter().find(|r| r.key.id == "full").unwrap();
    assert_eq!(full_row.total_tokens(), u128::from(u64::MAX) * 3);
    assert_eq!(full_row.cache_pct(), Some(50.0));
    assert_eq!(full_row.duration_seconds(), Some(7199));

    let zero_row = rows.iter().find(|r| r.key.id == "zero-cache").unwrap();
    assert_eq!(zero_row.cache_pct(), None);
    assert_eq!(zero_row.duration_seconds(), None);

    let clamped_row = rows.iter().find(|r| r.key.id == "clamped").unwrap();
    assert_eq!(clamped_row.duration_seconds(), Some(0));
}

#[test]
fn compatibility_fixture_matches_expected_row_metrics() {
    use agburn::pricing::{parse_sessions, session::normalize_unified_sessions};
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/migration_compatibility.json")).unwrap();
    let sessions = normalize_unified_sessions(
        &parse_sessions(&fixture["pricing_sessions"].to_string()).unwrap(),
    )
    .unwrap();
    let mut metadata = Metadata::default();
    link(
        &mut metadata,
        &key(Claude, "agent-abc123"),
        "11111111-1111-4111-8111-111111111111",
    );
    link(
        &mut metadata,
        &key(Codex, "33333333-3333-4333-8333-333333333333"),
        "22222222-2222-4222-8222-222222222222",
    );
    for (agent, id, title, started, updated) in [
        (
            Claude,
            "11111111-1111-4111-8111-111111111111",
            "Refactor billing export",
            Some("2026-11-30T09:00:00.500000+00:00"),
            Some("2026-11-30T11:00:00+00:00"),
        ),
        (
            Codex,
            "22222222-2222-4222-8222-222222222222",
            "Fix flaky test",
            Some("2026-11-29T16:00:00+00:00"),
            Some("2026-11-29T16:40:00+00:00"),
        ),
        (
            Antigravity,
            "44444444-4444-4444-8444-444444444444",
            "Review export",
            None,
            None,
        ),
    ] {
        metadata.record(
            key(agent, id),
            SessionMetadata {
                title: Some(title.into()),
                started: started.and_then(parse_timestamp),
                updated: updated.and_then(parse_timestamp),
                ..SessionMetadata::default()
            },
        );
    }

    let rows = select(build_rows(&sessions, &metadata).unwrap(), None, None);
    let expected = fixture["expected_rows"].as_array().unwrap();
    assert_eq!(rows.len(), expected.len());
    for ((row, exp), exp_share) in rows.iter().zip(expected).zip([73.5, 23.5, 2.9]) {
        assert_eq!(row.key.id, exp["id"].as_str().unwrap());
        assert_eq!(row.title, exp["title"].as_str().unwrap());
        assert_eq!(row.total_cost(), exp["total_cost"].as_f64().unwrap());
        assert_eq!(row.main_cost(), exp["main_cost"].as_f64().unwrap());
        assert_eq!(row.subagent_cost(), exp["subagent_cost"].as_f64().unwrap());
        assert_eq!(row.subagents, exp["subagents"].as_u64().unwrap() as usize);
        assert_eq!(row.input_tokens, exp["input_tokens"].as_u64().unwrap());
        assert_eq!(row.cache_tokens, exp["cache_tokens"].as_u64().unwrap());
        assert_eq!(row.output_tokens, exp["output_tokens"].as_u64().unwrap());
        assert_eq!(
            row.started,
            parse_timestamp(exp["started"].as_str().unwrap())
        );
        assert_eq!(
            row.updated,
            parse_timestamp(exp["updated"].as_str().unwrap())
        );
        assert_eq!(row.duration_seconds(), exp["duration_seconds"].as_u64());
        assert_eq!(row.cache_pct(), exp["cache_pct"].as_f64());
        assert_eq!(row.share_pct, exp_share);
    }
}

fn usage(model: &str, cost: f64) -> ModelUsage {
    ModelUsage {
        model: model.into(),
        cost,
        is_unpriced: false,
        input_tokens: 10,
        cache_tokens: 20,
        output_tokens: 3,
    }
}

fn tree_models(parent: Vec<ModelUsage>, subagent: Vec<ModelUsage>) -> Vec<ModelUsage> {
    let mut metadata = Metadata::default();
    link(&mut metadata, &key(Claude, "subagent"), "root");
    let sessions = [("root", parent), ("subagent", subagent)].map(|(id, models)| {
        let mut session = priced(Claude, id, models.iter().map(|usage| usage.cost).sum());
        session.models = models;
        session
    });
    build_rows(&sessions, &metadata).unwrap()[0]
        .models()
        .to_vec()
}

#[test]
fn models_are_summed_across_the_tree_costliest_first() {
    let models = tree_models(vec![usage("small", 1.0)], vec![usage("large", 5.0)]);
    assert_eq!(models, [usage("large", 5.0), usage("small", 1.0)]);

    let shared = tree_models(vec![usage("same", 1.0)], vec![usage("same", 2.0)]);
    assert_eq!(shared.len(), 1);
    assert_eq!((shared[0].cost, shared[0].input_tokens), (3.0, 20));
}

#[test]
fn usage_without_a_model_is_listed_as_unattributed() {
    let models = tree_models(vec![usage("model-a", 1.0)], Vec::new());
    assert_eq!(models.len(), 2);
    let rest = &models[1];
    assert_eq!(rest.model, UNATTRIBUTED_MODEL);
    assert_eq!(
        (
            rest.cost,
            rest.input_tokens,
            rest.cache_tokens,
            rest.output_tokens
        ),
        (0.0, 10, 20, 3)
    );

    let mut session = priced(Claude, "root", 3.0);
    session.models = vec![usage("model-a", 1.0)];
    let rows = build_rows(&[session], &Metadata::default()).unwrap();
    assert_eq!(rows[0].models()[0].cost, 2.0);
}
