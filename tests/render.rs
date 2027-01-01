use agburn::aggregate::{Row, build_rows, select};
use agburn::metadata::{Agent, Metadata, SessionKey, SessionMetadata};
use agburn::pricing::{
    parse_sessions,
    session::{ModelUsage, normalize_unified_sessions},
};
use agburn::render::{
    WatchOrder, fmt_duration, fmt_tokens, fmt_usd, render_csv, render_csv_by_model, render_json,
    render_json_by_model, render_jsonl, render_jsonl_by_model, render_pretty,
    render_pretty_by_model, report_list, row_to_json, watch_details, watch_inspector, watch_usd,
};
use agburn::timestamps::parse_timestamp;
use chrono::FixedOffset;
use serde_json::Value;

fn build_row(
    agent: Agent,
    id: &str,
    cost: f64,
    input_tokens: u64,
    started: Option<&str>,
    updated: Option<&str>,
) -> Row {
    let key = SessionKey {
        agent,
        id: id.into(),
    };
    let mut metadata = Metadata::default();
    metadata.record(
        key.clone(),
        SessionMetadata {
            title: Some("Sample session".into()),
            started: started.and_then(parse_timestamp),
            updated: updated.and_then(parse_timestamp),
            parent_id: None,
            source: None,
        },
    );
    let sessions = vec![agburn::pricing::session::PricedSession {
        key,
        cost,
        input_tokens,
        cache_tokens: 0,
        output_tokens: 0,
        started: None,
        updated: None,
        models: Vec::new(),
    }];
    select(build_rows(&sessions, &metadata).unwrap(), None, None)
        .into_iter()
        .next()
        .unwrap()
}

#[test]
fn fmt_duration_covers_all_unit_boundaries() {
    let cases = [
        (None, "-"),
        (Some(0), "0s"),
        (Some(59), "59s"),
        (Some(60), "1m"),
        (Some(3599), "59m"),
        (Some(3600), "1h00m"),
        (Some(86399), "23h59m"),
        (Some(86400), "1d0h"),
        (Some(90061), "1d1h"),
    ];
    for (seconds, expected) in cases {
        assert_eq!(fmt_duration(seconds), expected, "seconds={seconds:?}");
    }
}

#[test]
fn render_json_empty_rows_returns_empty_array_with_newline() {
    assert_eq!(render_json(&[], false, None).unwrap(), "[]\n");
}

#[test]
fn row_to_json_formats_missing_timestamps_duration_and_cache_pct() {
    let row = build_row(Agent::Claude, "abcdef123456", 0.0, 0, None, None);
    let value = row_to_json(&row, false, None);
    assert_eq!(value["started"], "");
    assert_eq!(value["updated"], "");
    assert_eq!(value["started_fmt"], "-");
    assert_eq!(value["updated_fmt"], "-");
    assert_eq!(value["duration_seconds"], Value::Null);
    assert_eq!(value["duration_fmt"], "-");
    assert_eq!(value["cache_pct"], Value::Null);
    assert_eq!(value["cache_pct_fmt"], "-");
    assert_eq!(value["short_id"], "abcdef12");
}

#[test]
fn row_to_json_toggles_share_pct_fields_with_show_pct() {
    let row = build_row(
        Agent::Codex,
        "1234567890",
        1.23456789,
        10,
        Some("2026-11-30T10:00:00Z"),
        Some("2026-11-30T10:05:00Z"),
    );

    let without_pct = row_to_json(&row, false, None);
    assert!(without_pct.get("share_pct").is_none());
    assert!(without_pct.get("share_pct_fmt").is_none());
    assert_eq!(without_pct["total_cost"], 1.234568);

    let with_pct = row_to_json(&row, true, None);
    assert_eq!(with_pct["share_pct"], 100.0);
    assert_eq!(with_pct["share_pct_fmt"], "100.0%");
}

#[test]
fn row_to_json_applies_display_offset_to_timestamps_and_formatted_times() {
    let row = build_row(
        Agent::Antigravity,
        "offset-test",
        1.0,
        5,
        Some("2026-11-30T23:30:00.250000+00:00"),
        Some("2026-12-01T01:15:00+00:00"),
    );

    let plus_two = FixedOffset::east_opt(2 * 3600).unwrap();
    let shifted_plus = row_to_json(&row, false, Some(plus_two));
    assert_eq!(shifted_plus["started"], "2026-12-01T01:30:00.250000+02:00");
    assert_eq!(shifted_plus["updated"], "2026-12-01T03:15:00+02:00");
    assert_eq!(shifted_plus["started_fmt"], "12-01 01:30");
    assert_eq!(shifted_plus["updated_fmt"], "12-01 03:15");

    let minus_eight = FixedOffset::west_opt(8 * 3600).unwrap();
    let shifted_minus = row_to_json(&row, false, Some(minus_eight));
    assert_eq!(shifted_minus["started"], "2026-11-30T15:30:00.250000-08:00");
    assert_eq!(shifted_minus["updated"], "2026-11-30T17:15:00-08:00");
    assert_eq!(shifted_minus["started_fmt"], "11-30 15:30");
    assert_eq!(shifted_minus["updated_fmt"], "11-30 17:15");
}

#[test]
fn render_json_matches_compatibility_fixture_expected_rows() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/migration_compatibility.json")).unwrap();
    let sessions = normalize_unified_sessions(
        &parse_sessions(&fixture["pricing_sessions"].to_string()).unwrap(),
    )
    .unwrap();
    let mut metadata = Metadata::default();
    for (agent, subagent, parent) in [
        (
            Agent::Claude,
            "agent-abc123",
            "11111111-1111-4111-8111-111111111111",
        ),
        (
            Agent::Codex,
            "33333333-3333-4333-8333-333333333333",
            "22222222-2222-4222-8222-222222222222",
        ),
    ] {
        metadata.record(
            SessionKey {
                agent,
                id: subagent.into(),
            },
            SessionMetadata {
                parent_id: Some(parent.into()),
                ..SessionMetadata::default()
            },
        );
    }
    for (agent, id, title, started, updated) in [
        (
            Agent::Claude,
            "11111111-1111-4111-8111-111111111111",
            "Refactor billing export",
            Some("2026-11-30T09:00:00.500000+00:00"),
            Some("2026-11-30T11:00:00+00:00"),
        ),
        (
            Agent::Codex,
            "22222222-2222-4222-8222-222222222222",
            "Fix flaky test",
            Some("2026-11-29T16:00:00+00:00"),
            Some("2026-11-29T16:40:00+00:00"),
        ),
        (
            Agent::Antigravity,
            "44444444-4444-4444-8444-444444444444",
            "Review export",
            None,
            None,
        ),
    ] {
        metadata.record(
            SessionKey {
                agent,
                id: id.into(),
            },
            SessionMetadata {
                title: Some(title.into()),
                started: started.and_then(parse_timestamp),
                updated: updated.and_then(parse_timestamp),
                ..SessionMetadata::default()
            },
        );
    }

    let rows = select(build_rows(&sessions, &metadata).unwrap(), None, None);
    let utc = FixedOffset::east_opt(0).unwrap();
    let rendered = render_json(&rows, false, Some(utc)).unwrap();
    assert!(rendered.ends_with('\n'));
    let parsed: Value = serde_json::from_str(&rendered).unwrap();
    assert_eq!(parsed, fixture["expected_rows"]);
}

fn build_titled_row(
    agent: Agent,
    id: &str,
    title: &str,
    cost: f64,
    tokens: (u64, u64, u64),
    times: (Option<&str>, Option<&str>),
) -> Row {
    let key = SessionKey {
        agent,
        id: id.into(),
    };
    let mut metadata = Metadata::default();
    let meta = SessionMetadata {
        title: Some(title.into()),
        started: times.0.and_then(parse_timestamp),
        updated: times.1.and_then(parse_timestamp),
        parent_id: None,
        source: None,
    };
    metadata.record(key.clone(), meta);
    let session = agburn::pricing::session::PricedSession {
        key,
        cost,
        input_tokens: tokens.0,
        cache_tokens: tokens.1,
        output_tokens: tokens.2,
        started: None,
        updated: None,
        models: Vec::new(),
    };
    select(build_rows(&[session], &metadata).unwrap(), None, None).remove(0)
}

#[test]
fn watch_preserves_large_finite_costs() {
    const SESSION_COST: f64 = 1e308;
    assert_eq!(watch_usd(SESSION_COST), "$1.000e308");
    assert_eq!(fmt_usd(SESSION_COST), "$1.000e308");
}

#[test]
fn json_preserves_largest_finite_cost() {
    let row = build_row(Agent::Claude, "session", f64::MAX, 0, None, None);
    assert_eq!(row_to_json(&row, false, None)["total_cost"], f64::MAX);
}

#[test]
fn fmt_tokens_and_fmt_usd_cover_boundaries() {
    assert_eq!(fmt_tokens(0), "0");
    assert_eq!(fmt_tokens(999), "999");
    assert_eq!(fmt_tokens(1_000), "1.0k");
    assert_eq!(fmt_tokens(999_999), "1000.0k");
    assert_eq!(fmt_tokens(1_000_000), "1.00M");
    assert_eq!(fmt_tokens(1_250_000), "1.25M");
    assert_eq!(fmt_usd(0.0), "$0.000");
    assert_eq!(fmt_usd(-0.0), "$0.000");
    assert_eq!(fmt_usd(0.0049999), "$0.005");
    assert_eq!(fmt_usd(0.005), "$0.005");
    assert_eq!(fmt_usd(12.5), "$12.500");
    assert_eq!(fmt_usd(1.234), "$1.234");
}

#[test]
fn render_jsonl_handles_empty_and_non_empty_rows() {
    assert_eq!(render_jsonl(&[], false, None).unwrap(), "");
    let r1 = build_row(Agent::Claude, "id-1", 1.0, 10, None, None);
    let r2 = build_row(Agent::Codex, "id-2", 3.0, 20, None, None);
    let rows = select(vec![r1, r2], None, None);
    for show_pct in [false, true] {
        let out = render_jsonl(&rows, show_pct, None).unwrap();
        assert!(out.ends_with('\n'));
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2);
        for (line, row) in lines.iter().zip(&rows) {
            assert!(!line.contains('\n'));
            let parsed: Value = serde_json::from_str(line).unwrap();
            assert_eq!(parsed, row_to_json(row, show_pct, None));
        }
    }
}

#[test]
fn render_csv_handles_empty_headers_pct_and_quoting() {
    let base = "agent,id,started,updated,duration_seconds,total_cost,main_cost,subagent_cost";
    let tail = "subagents,input_tokens,cache_tokens,output_tokens,cache_pct,title";
    assert_eq!(
        render_csv(&[], false, None, true),
        format!("{base},{tail}\n")
    );
    assert_eq!(
        render_csv(&[], true, None, true),
        format!("{base},share_pct,{tail}\n")
    );
    assert_eq!(render_csv(&[], false, None, false), "");

    let r_empty = build_titled_row(
        Agent::Claude,
        "id-q",
        "Fix, \"quote\"\nline2",
        0.0049999,
        (0, 0, 5),
        (None, None),
    );
    assert_eq!(
        render_csv(&[r_empty], true, None, false),
        "claude,id-q,,,,0.005,0.005,0,100.0,0,0,0,5,,\"Fix, \"\"quote\"\"\nline2\"\n"
    );

    let r_full = build_titled_row(
        Agent::Codex,
        "id-full",
        "Café",
        1.2345678,
        (100, 100, 50),
        (Some("2026-11-30T10:00:00Z"), Some("2026-11-30T10:01:00Z")),
    );
    let utc = FixedOffset::east_opt(0).unwrap();
    assert_eq!(
        render_csv(&[r_full], false, Some(utc), true),
        format!(
            "{base},{tail}\ncodex,id-full,2026-11-30T10:00:00+00:00,2026-11-30T10:01:00+00:00,60,1.234568,1.234568,0,0,100,100,50,50.0,Café\n"
        )
    );
}

#[test]
fn render_pretty_handles_empty_pct_and_r14_sanitization() {
    for show_pct in [false, true] {
        let empty = render_pretty(&[], show_pct, None);
        let lines: Vec<&str> = empty.lines().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].contains(" |  SHARE | "), show_pct);
        assert_eq!(lines[1], "-".repeat(lines[0].len() + 25));
        assert_eq!(lines[2], "(no sessions in window yet)");
    }

    let raw_title =
        "Café\x1b[31m Red\x1b[0m\x1b]8;;https://x\x07Link\x1b]8;;\x07\nNext\r\tTab\x00\x7f\u{9b}🚀";
    let row = build_titled_row(
        Agent::Claude,
        "abcdef123456",
        raw_title,
        12.5,
        (1_500, 500, 1_200_000),
        (Some("2026-11-30T10:00:00Z"), Some("2026-11-30T11:05:00Z")),
    );
    let utc = FixedOffset::east_opt(0).unwrap();
    let pretty = render_pretty(std::slice::from_ref(&row), true, Some(utc));
    let p_lines: Vec<&str> = pretty.lines().collect();
    assert_eq!(p_lines.len(), 3);
    assert_eq!(
        p_lines[2],
        "claude      | abcdef12 | 11-30 10:00 | 11-30 11:05 |  1h05m | $12.500 | $12.500 |        $0.000 | 100.0% |         0 |    1.5k |      500 |   1.20M |    25% | Café RedLink Next  Tab🚀"
    );

    let jsonl = render_jsonl(std::slice::from_ref(&row), false, Some(utc)).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(jsonl.trim_end()).unwrap()["title"],
        raw_title
    );
    assert!(render_csv(&[row], false, Some(utc), false).contains(&format!("\"{raw_title}\"")));
}

#[test]
fn render_pretty_aligns_column_headers_with_rows() {
    const LARGE_COST: f64 = 123.45;
    const EXTREME_COST: f64 = 1e308;
    let row = build_titled_row(
        Agent::Claude,
        "abcdef123456",
        "Test title",
        12.5,
        (1_500, 500, 1_200_000),
        (Some("2026-11-30T10:00:00Z"), Some("2026-11-30T11:05:00Z")),
    );
    let utc = FixedOffset::east_opt(0).unwrap();
    for cost in [LARGE_COST, EXTREME_COST] {
        let wide = build_row(Agent::Codex, "wide", cost, 0, None, None);
        for show_pct in [false, true] {
            let pretty = render_pretty(&[row.clone(), wide.clone()], show_pct, Some(utc));
            let lines: Vec<&str> = pretty.lines().collect();
            assert_eq!(lines.len(), 4);
            let header_pipes: Vec<usize> = lines[0].match_indices('|').map(|(i, _)| i).collect();
            for line in &lines[2..] {
                let row_pipes: Vec<usize> = line.match_indices('|').map(|(i, _)| i).collect();
                assert_eq!(header_pipes, row_pipes, "show_pct={show_pct}, {line}");
            }
        }
    }
}

fn row_with_model(cost: f64, is_unpriced: bool) -> Row {
    let session = agburn::pricing::session::PricedSession {
        key: SessionKey {
            agent: Agent::Claude,
            id: "abcdef123456".into(),
        },
        cost,
        input_tokens: 1_000,
        cache_tokens: 3_000,
        output_tokens: 5,
        started: None,
        updated: None,
        models: vec![ModelUsage {
            model: "model-a\x1b[31m".into(),
            cost,
            is_unpriced,
            input_tokens: 1_000,
            cache_tokens: 3_000,
            output_tokens: 5,
        }],
    };
    build_rows(&[session], &Metadata::default())
        .unwrap()
        .remove(0)
}

#[test]
fn watch_model_labels_distinguish_missing_single_and_unpriced_usage() {
    let offset = FixedOffset::east_opt(0).unwrap();
    for (row, label) in [
        (
            build_row(Agent::Claude, "empty", 0.0, 0, None, None),
            "Model  -",
        ),
        (
            build_row(Agent::Claude, "other", 1.0, 0, None, None),
            "Model  (unattributed)",
        ),
        (row_with_model(1.5, false), "Model  model-a"),
        (row_with_model(0.0, true), "Model  model-a  -"),
        (row_with_model(1.5, true), "Model  model-a  (partial)"),
    ] {
        const WIDTH: usize = 46;
        let lines = watch_details(&row, offset, WIDTH);
        assert!(lines.iter().any(|line| line == label), "{lines:?}");
        let model = label.strip_prefix("Model  ").unwrap();
        let lines = watch_inspector(&row, offset, WIDTH);
        let preview = lines
            .iter()
            .find(|line| line.starts_with("Model "))
            .unwrap();
        assert_eq!(preview, &format!("Model{model:>size$}", size = WIDTH - 7));
    }
}

#[test]
fn watch_model_breakdown_preserves_known_costs_and_scales_bars() {
    let sessions = parse_sessions(
        r#"[{"period":"sample","totalCost":7,"modelBreakdowns":[
        {"modelName":"small","cost":2},{"modelName":"large","cost":4,"missingPricing":true},
        {"modelName":"free","cost":0},{"modelName":"unknown","missingPricing":true}]}]"#,
    )
    .unwrap();
    let rows = build_rows(
        &normalize_unified_sessions(&sessions).unwrap(),
        &Metadata::default(),
    )
    .unwrap();
    let offset = FixedOffset::east_opt(0).unwrap();
    for render in [watch_inspector, watch_details] {
        let lines = render(&rows[0], offset, 46);
        let entry = |name: &str| {
            lines
                .iter()
                .position(|line| line.starts_with(name))
                .unwrap()
        };
        let large = entry("large");
        let small = entry("small");
        let other = entry("(unattributed)");
        assert!(large < small && small < other);
        assert!(lines[large].contains("≥$4.000"));
        assert!(lines[small].contains("$2.000"));
        assert!(lines[other].contains("$1.000"));
        let filled = |index: usize| lines[index].matches('█').count();
        assert!(filled(other) > 0);
        let tracked = lines[large].matches('░').count();
        if tracked > 0 {
            let width = filled(large) + tracked;
            for (index, cost) in [(large, 4), (small, 2), (other, 1)] {
                assert_eq!(filled(index), (width * cost + 3) / 7);
                assert_eq!(filled(index) + lines[index].matches('░').count(), width);
            }
        } else {
            assert_eq!(filled(large), filled(small) * 2);
        }
    }
    let preview = watch_inspector(&rows[0], offset, 46);
    assert!(preview.iter().any(|line| line == "+2 more  Enter Details"));
    let lines = watch_details(&rows[0], offset, 46);
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("unknown") && line.ends_with('-'))
    );
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("free") && line.ends_with("$0.000"))
    );
}

#[test]
fn watch_model_breakdown_fits_narrow_unicode_and_zero_costs() {
    use unicode_width::UnicodeWidthStr;
    let sessions = parse_sessions(
        r#"[{"period":"sample","modelBreakdowns":[
        {"modelName":"模型模型模型模型模型模型","cost":0},{"modelName":"free","cost":0}]}]"#,
    )
    .unwrap();
    let rows = build_rows(
        &normalize_unified_sessions(&sessions).unwrap(),
        &Metadata::default(),
    )
    .unwrap();
    let offset = FixedOffset::east_opt(0).unwrap();
    for (lines, expected) in [
        (watch_inspector(&rows[0], offset, 18), 4),
        (watch_details(&rows[0], offset, 18), 5),
    ] {
        assert!(
            lines
                .iter()
                .all(|line| line.width() <= 18 && !line.contains('█'))
        );
        assert_eq!(
            lines.iter().filter(|line| line.contains("$0.000")).count(),
            expected
        );
    }
    assert!(
        watch_details(&rows[0], offset, 18)
            .concat()
            .contains("模型模型模型模型模型模型")
    );
}

#[test]
fn watch_details_keep_the_subagent_cost_whole_on_narrow_terminals() {
    use unicode_width::UnicodeWidthStr;
    let sessions = parse_sessions(
        r#"[{"period":"root","totalCost":4},{"period":"first","totalCost":4},
        {"period":"second","totalCost":4}]"#,
    )
    .unwrap();
    let mut metadata = Metadata::default();
    for id in ["first", "second"] {
        metadata.record(
            SessionKey {
                agent: Agent::Claude,
                id: id.into(),
            },
            SessionMetadata {
                parent_id: Some("root".into()),
                ..SessionMetadata::default()
            },
        );
    }
    let rows = build_rows(&normalize_unified_sessions(&sessions).unwrap(), &metadata).unwrap();
    let offset = FixedOffset::east_opt(0).unwrap();
    for width in [18, 19, 20] {
        let lines = watch_details(&rows[0], offset, width);
        assert!(
            lines.iter().any(|line| line.starts_with("Sub")
                && line.ends_with("$8.000")
                && line.width() == width),
            "{width}: {lines:?}"
        );
    }
}

#[test]
fn pretty_by_model_inlines_single_entries_and_marks_missing_usage() {
    let mut single = row_with_model(1.5, false);
    single.title = "Sample\nchat".into();
    let rows = [
        single,
        build_row(Agent::Claude, "unknown", 1.0, 0, None, None),
        build_row(Agent::Claude, "empty", 0.0, 0, None, None),
    ];
    let out = render_pretty_by_model(&rows, false, None);
    let lines: Vec<_> = out.lines().collect();
    assert_eq!(lines.len(), 5);
    let model = lines[0].find("MODEL").unwrap();
    let total = lines[2].find("$").unwrap();
    assert!(lines[0].contains("DUR  MODEL"));
    assert!(!out.contains(['|', '\x1b']));
    assert_eq!(lines[2][model..total].trim(), "model-a");
    assert!(lines[2].ends_with("Sample chat"));
    assert_eq!(lines[3][model..total].trim(), "(unattributed)");
    assert_eq!(lines[4][model..total].trim(), "-");
}

#[test]
fn pretty_by_model_aligns_cost_ordered_details_with_and_without_share() {
    let sessions = parse_sessions(
        r#"[{"period":"sample","totalCost":7,"inputTokens":12,"cacheReadTokens":4,"outputTokens":7,
        "modelBreakdowns":[{"modelName":"short","cost":2},{"modelName":"long-model-name","cost":4,
        "inputTokens":12,"cacheReadTokens":4,"outputTokens":7}]}]"#,
    )
    .unwrap();
    let rows = build_rows(
        &normalize_unified_sessions(&sessions).unwrap(),
        &Metadata::default(),
    )
    .unwrap();
    for show_pct in [false, true] {
        let out = render_pretty_by_model(&rows, show_pct, None);
        let lines: Vec<_> = out.lines().collect();
        assert_eq!(lines.len(), 6);
        let header = lines[0];
        assert_eq!(header.contains("SHARE"), show_pct);
        let model = header.find("MODEL").unwrap();
        let total_end = header.find("TOTAL").unwrap() + "TOTAL".len();
        assert!(header.contains("SUBAGENT COST"));
        let subagents_end = header.find("SUBAGENTS").unwrap() + "SUBAGENTS".len();
        assert_eq!(lines[2][model..].split("  ").next(), Some("2 models"));
        assert_eq!(lines[2][total_end..subagents_end].contains('%'), show_pct);
        for (line, name, cost) in [
            (lines[3], "long-model-name", "$4.000"),
            (lines[4], "short", "$2.000"),
            (lines[5], "(unattributed)", "$1.000"),
        ] {
            assert!(line[..model].trim().is_empty());
            assert!(line[model..].starts_with(&format!("  {name}")));
            assert!(line[..total_end].ends_with(cost));
            assert!(line[total_end..subagents_end].trim().is_empty());
        }
        for (column, value) in [
            (" IN", "12"),
            ("CACHE", "4"),
            ("OUT", "7"),
            ("CACHE%", "25%"),
        ] {
            let end = header.find(column).unwrap() + column.len();
            assert!(lines[3][..end].ends_with(value), "{column} {out}");
        }
        assert_eq!(
            lines[3].find("$4.000").unwrap(),
            model + "  long-model-name   ".len()
        );
    }
}

#[test]
fn pretty_by_model_aligns_unicode_names_by_terminal_width() {
    use unicode_width::UnicodeWidthStr;

    let sessions = parse_sessions(
        r#"[{"period":"wide","totalCost":1,"modelBreakdowns":[{"modelName":"模型","cost":1}]},
        {"period":"accent","totalCost":1,"modelBreakdowns":[{"modelName":"e\u0301","cost":1}]},
        {"period":"both","totalCost":2,"modelBreakdowns":[{"modelName":"模型模型","cost":1},
        {"modelName":"e\u0301","cost":1}]}]"#,
    )
    .unwrap();
    let rows = build_rows(
        &normalize_unified_sessions(&sessions).unwrap(),
        &Metadata::default(),
    )
    .unwrap();
    let out = render_pretty_by_model(&rows, true, None);
    let header = out.lines().next().unwrap();
    let total_end = header.find("TOTAL").unwrap() + "TOTAL".len();
    for line in out.lines().skip(2) {
        let (prefix, _) = line.split_once('$').unwrap();
        assert_eq!(prefix.width() + "$1.000".len(), total_end, "{line}");
    }
}

#[test]
fn pretty_by_model_shows_no_cost_for_an_unpriced_model() {
    let out = render_pretty_by_model(&[row_with_model(0.0, true)], true, None);
    let lines: Vec<_> = out.lines().collect();
    assert_eq!(lines.len(), 4);
    let total_end = lines[0].find("TOTAL").unwrap() + "TOTAL".len();
    assert!(lines[2][..total_end].ends_with("$0.000"));
    let model = lines[0].find("MODEL").unwrap();
    assert!(lines[3][model..].starts_with("  model-a"));
    assert!(lines[3][..total_end].ends_with('-'));
}

#[test]
fn json_by_model_adds_a_models_array_to_each_session() {
    let rows = [row_with_model(1.5, false), row_with_model(0.0, true)];
    let values: Value =
        serde_json::from_str(&render_json_by_model(&rows, false, None).unwrap()).unwrap();
    assert_eq!(
        values[0]["models"],
        serde_json::json!([{"model": "model-a\u{1b}[31m", "cost": 1.5, "input_tokens": 1000,
            "cache_tokens": 3000, "output_tokens": 5, "cache_pct": 75.0}])
    );
    assert_eq!(values[1]["models"][0]["cost"], Value::Null);
    let lines = render_jsonl_by_model(&rows, false, None).unwrap();
    let parsed: Vec<Value> = lines
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(Value::Array(parsed), values);
}

#[test]
fn csv_by_model_writes_model_figures_on_each_line() {
    let out = render_csv_by_model(&[row_with_model(1.5, false)], true, None, true);
    assert_eq!(
        out,
        "agent,id,model,started,updated,duration_seconds,total_cost,main_cost,subagent_cost,\
         share_pct,subagents,input_tokens,cache_tokens,output_tokens,cache_pct,title\n\
         claude,abcdef123456,model-a\u{1b}[31m,,,,1.5,,,,0,1000,3000,5,75.0,(untitled)\n"
    );
}

#[test]
fn csv_by_model_keeps_a_session_without_model_usage() {
    let row = build_row(Agent::Claude, "idle", 0.0, 0, None, None);
    let out = render_csv_by_model(&[row], false, None, false);
    assert_eq!(out, "claude,idle,,,,,0,,,0,0,0,0,,Sample session\n");
}

#[test]
fn explorer_columns_reserve_the_same_cells_for_short_and_full_lists() {
    const WIDTH: usize = 77;
    const SEPARATORS: [usize; 4] = [36, 47, 56, 67];
    let now = parse_timestamp("2025-01-01T12:00:00Z").unwrap();
    let row = build_row(Agent::Codex, "session", 1.0, 0, None, None);
    let list = report_list(&[row], now, WatchOrder::Updated, WIDTH, None);
    for line in list.text.lines().step_by(2) {
        let separators: Vec<_> = line
            .char_indices()
            .filter(|&(_, c)| c == '│')
            .map(|(i, _)| line[..i].chars().count())
            .collect();
        assert_eq!(separators, SEPARATORS);
    }
    assert!(list.text.contains("$1.000 "));
}

#[test]
fn updated_marks_only_activity_within_five_minutes_of_refresh() {
    let now = parse_timestamp("2025-01-01T12:00:00Z").unwrap();
    for (updated, marked) in [
        (Some("2025-01-01T11:55:00Z"), true),
        (Some("2025-01-01T11:54:59Z"), false),
        (Some("2025-01-01T12:00:01Z"), false),
        (None, false),
    ] {
        let row = build_row(Agent::Codex, "session", 1.0, 0, None, updated);
        let list = report_list(&[row], now, WatchOrder::Updated, 80, None);
        assert_eq!(list.text.contains("●"), marked);
    }
}
