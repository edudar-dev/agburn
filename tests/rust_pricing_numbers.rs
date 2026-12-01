use agburn::pricing::parse_sessions;
use serde_json::{Value, json};

const COST_FIELDS: [&str; 3] = ["totalCost", "costUSD", "cost"];
const TOKEN_FIELDS: [&str; 7] = [
    "inputTokens",
    "cacheCreationTokens",
    "cacheReadTokens",
    "cachedInputTokens",
    "outputTokens",
    "reasoningOutputTokens",
    "totalTokens",
];

fn field_error(field: &str, value: &str, requirement: &str) {
    let output = format!(r#"[{{}},{{"{field}":{value}}}]"#);
    assert_eq!(
        parse_sessions(&output).unwrap_err(),
        format!("invalid pricing session at index 1: {field} must be {requirement}"),
        "{output}"
    );
}

#[test]
fn invalid_cost_values_identify_the_field_and_row() {
    for field in COST_FIELDS {
        for value in [
            "null",
            "true",
            "{}",
            "[]",
            r#""""#,
            r#""bad""#,
            r#""NaN""#,
            r#""Infinity""#,
            r#""-inf""#,
            r#""1e309""#,
        ] {
            field_error(field, value, "a finite number or numeric string");
        }
    }
}

#[test]
fn invalid_token_values_identify_the_field_and_row() {
    for field in TOKEN_FIELDS {
        for value in [
            "null",
            "false",
            "{}",
            "[]",
            "-1",
            "1.5",
            "1.0",
            "1e2",
            "18446744073709551616",
            r#""18446744073709551616""#,
            r#""-1""#,
            r#""1.5""#,
            r#""1.0""#,
            r#""1e2""#,
            r#""NaN""#,
            r#""Infinity""#,
            r#""""#,
            r#""bad""#,
        ] {
            field_error(field, value, "a nonnegative integer within u64");
        }
    }
}

#[test]
fn finite_cost_numbers_and_strings_are_preserved() {
    for field in COST_FIELDS {
        for value in ["0", "-0.25", "1e100", r#""0""#, r#""-0.25""#, r#""1e100""#] {
            let output = format!(r#"[{{"{field}":{value}}}]"#);
            assert_eq!(
                json!(parse_sessions(&output).unwrap()),
                serde_json::from_str::<Value>(&output).unwrap()
            );
        }
    }
}

#[test]
fn token_integers_preserve_zero_and_large_exact_counts() {
    for field in TOKEN_FIELDS {
        for value in [
            "0",
            "9007199254740993",
            "18446744073709551615",
            r#""0""#,
            r#""123""#,
            r#""9007199254740993""#,
            r#""18446744073709551615""#,
        ] {
            let output = format!(r#"[{{"{field}":{value}}}]"#);
            let sessions = parse_sessions(&output).unwrap();
            assert_eq!(json!(sessions).to_string(), output);
        }
    }
}

#[test]
fn missing_fields_and_unknown_values_remain_unchanged() {
    let output = r#"[{"future":null,"usage":{"inputTokens":"bad"}},{}]"#;
    assert_eq!(json!(parse_sessions(output).unwrap()).to_string(), output);
}

#[test]
fn invalid_alias_is_rejected_even_when_another_alias_is_valid() {
    let output = r#"[{"totalCost":1,"costUSD":"bad","inputTokens":100}]"#;
    assert_eq!(
        parse_sessions(output).unwrap_err(),
        "invalid pricing session at index 0: costUSD must be a finite number or numeric string"
    );
}

#[test]
fn cache_and_reasoning_counts_are_not_normalized() {
    let output = json!([{
        "agent": "codex", "inputTokens": 100, "cacheCreationTokens": 20,
        "cacheReadTokens": 40, "cachedInputTokens": 40, "outputTokens": 10,
        "reasoningOutputTokens": 5, "totalTokens": 170,
    }]);
    assert_eq!(json!(parse_sessions(&output.to_string()).unwrap()), output);
}
