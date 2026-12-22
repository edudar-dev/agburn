use agburn::metadata::Agent;
use agburn::pricing::{
    parse_sessions,
    session::{ModelUsage, normalize_focused_sessions, normalize_unified_sessions},
};
use agburn::timestamps::parse_timestamp;
use serde_json::{Value, json};

fn normalize(value: Value) -> Vec<agburn::pricing::session::PricedSession> {
    normalize_unified_sessions(&parse_sessions(&value.to_string()).unwrap()).unwrap()
}

#[test]
fn unified_cache_reads_never_reduce_input_for_any_agent() {
    for agent in ["CLAUDE", "Codex", "antigravity"] {
        for cache in [40, 100, 140] {
            let rows = normalize(json!([{
                "agent": agent, "period": "same", "inputTokens": 100,
                "cacheReadTokens": cache, "outputTokens": 10
            }]));
            assert_eq!(rows.len(), 1);
            assert_eq!((rows[0].input_tokens, rows[0].cache_tokens), (100, cache));
        }
    }
}

#[test]
fn cache_writes_add_to_input_and_reasoning_is_already_in_output() {
    let rows = normalize(json!([{
        "id": "session", "inputTokens": 100, "cacheCreationTokens": "20",
        "outputTokens": 10, "reasoningOutputTokens": 5
    }]));
    assert_eq!((rows[0].input_tokens, rows[0].output_tokens), (120, 10));
}

#[test]
fn first_present_alias_wins_even_when_zero() {
    let rows = normalize(json!([
        {"id":"a", "totalCost":"0", "costUSD":2, "cost":3,
         "cacheReadTokens":"0", "cachedInputTokens":40},
        {"id":"b", "costUSD":"0.000000123", "cost":3, "cachedInputTokens":"42"},
        {"id":"c", "cost":"2.5"}
    ]));
    assert_eq!((rows[0].cost, rows[0].cache_tokens), (0.0, 0));
    assert_eq!((rows[1].cost, rows[1].cache_tokens), (0.000000123, 42));
    assert_eq!(rows[2].cost, 2.5);
}

#[test]
fn missing_numbers_default_to_zero_and_large_counts_remain_exact() {
    const EXACT_COUNT: u64 = 9_007_199_254_740_993;
    let rows = normalize(json!([
        {"id":"empty"}, {"id":"large", "inputTokens":EXACT_COUNT.to_string(),
         "cacheReadTokens":u64::MAX, "outputTokens":EXACT_COUNT}
    ]));
    assert_eq!(
        (
            rows[0].cost,
            rows[0].input_tokens,
            rows[0].cache_tokens,
            rows[0].output_tokens
        ),
        (0.0, 0, 0, 0)
    );
    assert_eq!(
        (
            rows[1].input_tokens,
            rows[1].cache_tokens,
            rows[1].output_tokens
        ),
        (EXACT_COUNT, u64::MAX, EXACT_COUNT)
    );
}

#[test]
fn input_plus_cache_writes_overflow_is_actionable() {
    let sessions = parse_sessions(
        &json!([{"id":"overflow", "inputTokens":u64::MAX,
        "cacheCreationTokens":1}])
        .to_string(),
    )
    .unwrap();
    let error = normalize_unified_sessions(&sessions).unwrap_err();
    assert!(error.contains("index 0") && error.contains("inputTokens + cacheCreationTokens"));
}

#[test]
fn identities_are_normalized_and_agent_qualified_without_deduplication() {
    const UUID: &str = "11111111-1111-4111-8111-111111111111";
    let rows = normalize(json!([
        {"period":format!("/logs/rollout-{UUID}.jsonl"), "sessionId":"ignored", "id":"ignored"},
        {"sessionId":"/logs/agent-abc_123.jsonl", "id":"ignored"},
        {"id":"/logs/plain.jsonl"}, {"agent":"codex", "id":"plain"},
        {"agent":"antigravity", "id":"plain"}, {"id":"plain"},
        {"agent":"gemini"}
    ]));
    assert_eq!(
        rows.iter()
            .map(|row| row.key.id.as_str())
            .collect::<Vec<_>>(),
        [UUID, "agent-abc_123", "plain", "plain", "plain", "plain"]
    );
    assert_eq!(
        rows.iter().map(|row| row.key.agent).collect::<Vec<_>>(),
        [
            Agent::Claude,
            Agent::Claude,
            Agent::Claude,
            Agent::Codex,
            Agent::Antigravity,
            Agent::Claude
        ]
    );
}

#[test]
fn supported_rows_require_nonblank_string_identity_and_string_agent() {
    for row in [
        json!({}),
        json!({"id":" "}),
        json!({"period":"", "sessionId":"valid"}),
        json!({"period":42,"id":"valid"}),
        json!({"id":null}),
        json!({"id":"/"}),
        json!({"agent":false,"id":"valid"}),
    ] {
        let sessions = parse_sessions(&json!([row]).to_string()).unwrap();
        let error = normalize_unified_sessions(&sessions).unwrap_err();
        assert!(error.contains("index 0"), "{error}");
        assert!(
            error.contains("agent") || error.contains("session ID"),
            "{error}"
        );
    }
}

#[test]
fn manually_constructed_invalid_numeric_maps_return_errors_without_panicking() {
    for row in [
        json!({"id":"a","inputTokens":null}),
        json!({"id":"a","totalCost":"NaN"}),
    ] {
        let session = row.as_object().unwrap().clone();
        assert!(normalize_unified_sessions(&[session]).is_err());
    }
}

#[test]
fn portable_fixture_preserves_individual_costs_and_duplicate_records() {
    let fixture: Value =
        serde_json::from_str(include_str!("../fixtures/migration_compatibility.json")).unwrap();
    let rows = normalize(fixture["pricing_sessions"].clone());
    assert_eq!(
        rows.iter().map(|row| row.cost).collect::<Vec<_>>(),
        [10.0, 2.5, 3.0, 1.0, 99.0, 0.5]
    );
    assert_eq!(
        (
            rows[0].input_tokens,
            rows[0].cache_tokens,
            rows[0].output_tokens
        ),
        (150, 1000, 20)
    );
    assert_eq!(rows[1].key.id, "agent-abc123");
    assert_eq!(rows[3].key, rows[4].key);
    assert_eq!((rows[0].started, rows[0].updated), (None, None));
    assert_eq!(
        (rows[5].started, rows[5].updated),
        (
            parse_timestamp("2026-11-28T08:00:00Z"),
            parse_timestamp("2026-11-28T08:05:00Z"),
        )
    );
}

#[test]
fn activity_timestamps_follow_precedence_and_ignore_invalid_values() {
    let rows = normalize(json!([
        {
            "id": "precedence",
            "firstActivity": "2026-11-30T09:00:00+05:30",
            "lastActivity": "2026-11-30T10:00:00Z",
            "metadata": {
                "firstActivity": "2026-11-30T08:00:00Z",
                "lastActivity": "2026-11-30T11:00:00-08:00"
            }
        },
        {
            "id": "fallback-from-invalid",
            "firstActivity": 123,
            "lastActivity": "2026-11-30T12:00:00Z",
            "metadata": {
                "firstActivity": "2026-11-30T07:00:00Z",
                "lastActivity": "not-a-timestamp"
            }
        },
        {
            "id": "non-object-metadata-and-unparseable",
            "firstActivity": "not-a-timestamp",
            "lastActivity": null,
            "metadata": ["unexpected"]
        }
    ]));
    assert_eq!(
        (rows[0].started, rows[0].updated),
        (
            parse_timestamp("2026-11-30T09:00:00+05:30"),
            parse_timestamp("2026-11-30T11:00:00-08:00"),
        )
    );
    assert_eq!(rows[0].started.unwrap().offset().local_minus_utc(), 19_800);
    assert_eq!(rows[0].updated.unwrap().offset().local_minus_utc(), -28_800);
    assert_eq!(
        (rows[1].started, rows[1].updated),
        (
            parse_timestamp("2026-11-30T07:00:00Z"),
            parse_timestamp("2026-11-30T12:00:00Z"),
        )
    );
    assert_eq!((rows[2].started, rows[2].updated), (None, None));
}

#[test]
fn focused_sessions_assign_selected_agent_when_missing_and_keep_input_uncached() {
    let codex_sessions = parse_sessions(
        &json!({
            "sessions": [
                {"sessionId": "cx-1", "costUSD": 2.5, "inputTokens": 100, "cacheReadTokens": 40, "outputTokens": 15},
                {"agent": "claude", "sessionId": "cl-skip", "totalCost": 9.0, "inputTokens": 1, "outputTokens": 1},
                {"agent": "codex", "sessionId": "cx-2", "costUSD": 1.0, "inputTokens": 50, "cacheReadTokens": 80, "outputTokens": 5}
            ]
        })
        .to_string(),
    )
    .unwrap();
    let codex_rows = normalize_focused_sessions(&codex_sessions, Agent::Codex).unwrap();
    assert_eq!(codex_rows.len(), 2);
    assert_eq!(codex_rows[0].key.agent, Agent::Codex);
    assert_eq!(codex_rows[0].key.id, "cx-1");
    assert_eq!(codex_rows[0].cost, 2.5);
    assert_eq!(
        (
            codex_rows[0].input_tokens,
            codex_rows[0].cache_tokens,
            codex_rows[0].output_tokens
        ),
        (100, 40, 15)
    );
    assert_eq!(codex_rows[1].key.agent, Agent::Codex);
    assert_eq!(codex_rows[1].key.id, "cx-2");
    assert_eq!(
        (codex_rows[1].input_tokens, codex_rows[1].cache_tokens),
        (50, 80)
    );

    let ag_sessions = parse_sessions(
        &json!({
            "sessions": [
                {"sessionId": "ag-1", "totalCost": 3.25, "inputTokens": 70, "cacheReadTokens": 20, "outputTokens": 10}
            ]
        })
        .to_string(),
    )
    .unwrap();
    let ag_rows = normalize_focused_sessions(&ag_sessions, Agent::Antigravity).unwrap();
    assert_eq!(ag_rows.len(), 1);
    assert_eq!(ag_rows[0].key.agent, Agent::Antigravity);
    assert_eq!(ag_rows[0].key.id, "ag-1");
    assert_eq!(ag_rows[0].input_tokens, 70);

    let bad_agent =
        parse_sessions(&json!([{"agent": 42, "sessionId": "cx-bad"}]).to_string()).unwrap();
    let error = normalize_focused_sessions(&bad_agent, Agent::Codex).unwrap_err();
    assert!(
        error.contains("index 0") && error.contains("agent"),
        "{error}"
    );
}

fn models_of(session: &str) -> Vec<ModelUsage> {
    let sessions = parse_sessions(&format!("[{session}]")).unwrap();
    normalize_unified_sessions(&sessions)
        .unwrap()
        .remove(0)
        .models
}

#[test]
fn model_breakdowns_become_model_usage_with_cache_writes_as_input() {
    let models = models_of(
        r#"{"period":"a","modelBreakdowns":[{"modelName":"model-a","cost":1.5,
        "inputTokens":10,"cacheCreationTokens":5,"cacheReadTokens":20,"outputTokens":3}]}"#,
    );
    assert_eq!(
        models,
        [ModelUsage {
            model: "model-a".into(),
            cost: 1.5,
            is_unpriced: false,
            input_tokens: 15,
            cache_tokens: 20,
            output_tokens: 3,
        }]
    );
}

#[test]
fn model_breakdown_flagged_missing_pricing_is_unpriced() {
    let models = models_of(
        r#"{"period":"a","modelBreakdowns":[{"modelName":"model-a","missingPricing":true}]}"#,
    );
    assert!(models[0].is_unpriced);
}

#[test]
fn malformed_model_breakdown_entries_are_skipped() {
    let models = models_of(
        r#"{"period":"a","modelBreakdowns":[7,{"cost":1},{"modelName":" "},
        {"modelName":"bad-cost","cost":"x"},{"modelName":"bad-count","inputTokens":-1},
        {"modelName":"model-a"}]}"#,
    );
    let names: Vec<_> = models.iter().map(|usage| usage.model.as_str()).collect();
    assert_eq!(names, ["model-a"]);
}
